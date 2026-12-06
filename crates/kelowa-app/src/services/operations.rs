//! Serial operation scheduling, deduplication, progress, and cancellation.

use super::*;

impl Services {
    /// Queues package operations serially and persists their visible state.
    pub fn start_operation<F, Fut>(self: &Arc<Self>, label: impl Into<String>, task: F) -> u64
    where
        F: FnOnce(CancelToken, Progress) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<String>> + Send + 'static,
    {
        let label = label.into();
        self.start_operation_key(label.clone(), label, task)
    }

    pub fn start_operation_key<F, Fut>(
        self: &Arc<Self>,
        key: impl Into<String>,
        label: impl Into<String>,
        task: F,
    ) -> u64
    where
        F: FnOnce(CancelToken, Progress) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<String>> + Send + 'static,
    {
        let key = key.into();
        let label = label.into();
        let _gate = self
            .operation_gate
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Ok(active) = self.active_key.lock()
            && let Some((id, active_name)) = active.as_ref()
            && active_name == &key
        {
            return *id;
        }
        if let Ok(queue) = self.operation_queue.lock()
            && let Some(existing) = queue.iter().find(|operation| operation.key == key)
        {
            return existing.id;
        }
        let id = self
            .db
            .record_operation(&label, "queued", std::process::id())
            .map(|id| id as u64)
            .unwrap_or_else(|_| self.next_op.fetch_add(1, Ordering::SeqCst));
        let cancel = CancelToken::new();
        let tx = self.tx.clone();
        let progress_tx = tx.clone();
        let db = self.db.clone();
        let last_progress = Arc::new(Mutex::new(
            std::time::Instant::now() - Duration::from_secs(1),
        ));
        let progress = Progress::new(move |event| {
            let frequent = matches!(&event, ProgressEvent::Fraction(..) | ProgressEvent::Log(..));
            if frequent && let Ok(mut last) = last_progress.lock() {
                if last.elapsed() < Duration::from_millis(100) {
                    return;
                }
                *last = std::time::Instant::now();
            }
            let (message, fraction) = match &event {
                ProgressEvent::Stage(message)
                | ProgressEvent::Done(message)
                | ProgressEvent::Failed(message) => (Some(message.clone()), None),
                ProgressEvent::Fraction(fraction, message) => {
                    (Some(message.clone()), Some(fraction.clamp(0.0, 1.0)))
                }
                ProgressEvent::Log(message) => (Some(message.clone()), None),
                ProgressEvent::Critical(_) => (None, None),
            };
            if let Some(message) = message {
                let _ = db.update_operation(id as i64, "running", &message, fraction, None);
            }
            let event = AppEvent::Operation { id, event };
            if frequent {
                let _ = progress_tx.try_send(event);
            } else {
                let _ = progress_tx.send_blocking(event);
            }
        });
        let mut pending = Some(PendingOperation {
            id,
            key: key.clone(),
            label: label.clone(),
            cancel: cancel.clone(),
            future: Box::pin(task(cancel.clone(), progress)),
        });

        let mut start_now = false;
        if let Ok(mut active) = self.active_cancel.lock() {
            if active.is_none() {
                *active = Some((id, cancel));
                if let Ok(mut active_key) = self.active_key.lock() {
                    *active_key = Some((id, key.clone()));
                }
                start_now = true;
            } else if let Ok(mut queue) = self.operation_queue.lock()
                && let Some(pending) = pending.take()
            {
                queue.push_back(pending);
            }
        }
        if start_now {
            if let Some(pending) = pending {
                self.run_operation(pending);
            }
        } else {
            let _ = self
                .tx
                .try_send(AppEvent::OperationQueued { id, key, label });
            self.load_operation_history();
        }
        id
    }

    fn run_operation(self: &Arc<Self>, pending: PendingOperation) {
        let id = pending.id;
        let key = pending.key.clone();
        let label = pending.label.clone();
        let is_install = label.starts_with("Installing ");
        let _ = self
            .db
            .update_operation(id as i64, "running", "Starting", None, None);
        if is_install {
            let _ = self.db.set_meta("active_install", &label);
        }
        let _ = self
            .tx
            .try_send(AppEvent::OperationStarted { id, key, label });
        let services = self.clone();
        self.runtime.spawn(async move {
            let result = pending.future.await;
            if is_install {
                let _ = services.db.set_meta("active_install", "");
            }
            let (ok, status, message) = match result {
                Ok(message) => (true, "completed", message),
                Err(Error::Cancelled) => (false, "cancelled", "Operation cancelled".to_string()),
                Err(error) => (false, "failed", error.user_message()),
            };
            let error = (!ok).then_some(message.as_str());
            let _ = services
                .db
                .update_operation(id as i64, status, &message, None, error);
            let _ = services
                .tx
                .send(AppEvent::OperationDone { id, ok, message })
                .await;
            let refresh = services.clone();
            services.runtime.spawn(async move {
                refresh.refresh_state().await;
                refresh.load_downloads();
                refresh.load_operation_history();
            });

            let next = if let Ok(mut active) = services.active_cancel.lock() {
                active.take();
                if let Ok(mut active_key) = services.active_key.lock() {
                    active_key.take();
                }
                if let Ok(mut queue) = services.operation_queue.lock() {
                    let next = queue.pop_front();
                    if let Some(next) = &next {
                        *active = Some((next.id, next.cancel.clone()));
                        if let Ok(mut active_key) = services.active_key.lock() {
                            *active_key = Some((next.id, next.key.clone()));
                        }
                    }
                    next
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(next) = next {
                services.run_operation(next);
            } else {
                let _ = services.tx.send(AppEvent::OperationsIdle).await;
            }
        });
    }

    pub fn cancel_operation_by_id(self: &Arc<Self>, id: u64) {
        if let Ok(active) = self.active_cancel.lock()
            && let Some((active_id, cancel)) = active.as_ref()
            && *active_id == id
        {
            cancel.cancel();
            return;
        }
        let removed = self.operation_queue.lock().ok().and_then(|mut queue| {
            let index = queue.iter().position(|operation| operation.id == id)?;
            queue.remove(index)
        });
        if removed.is_some() {
            let message = "Operation cancelled";
            let _ = self
                .db
                .update_operation(id as i64, "cancelled", message, None, None);
            let _ = self.tx.try_send(AppEvent::OperationDone {
                id,
                ok: false,
                message: message.into(),
            });
            self.load_operation_history();
        }
    }
}
