//! Probe the backend of the actual window. All compositor I/O runs on a worker.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[derive(Clone, Copy)]
pub enum Target {
    X11(u32),
    Wayland,
    Other,
}

impl Target {
    pub fn for_window(window: &impl HasWindowHandle) -> Self {
        match window.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Xcb(handle)) => Self::X11(handle.window.get()),
            Ok(RawWindowHandle::Wayland(_)) => Self::Wayland,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Capabilities {
    pub opacity: bool,
    pub blur: bool,
}

#[cfg(target_os = "linux")]
pub fn configure(target: Target, _percent: u8, blur: bool) -> anyhow::Result<Capabilities> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, PropMode};
    use x11rb::wrapper::ConnectionExt as _;
    let Target::X11(window) = target else {
        return Ok(Capabilities {
            opacity: false,
            blur: matches!(target, Target::Wayland) && wayland_blur()?,
        });
    };
    let (conn, _) = x11rb::connect(None)?;
    let root = conn.get_geometry(window)?.reply()?.root;
    let screen = conn
        .setup()
        .roots
        .iter()
        .position(|s| s.root == root)
        .ok_or_else(|| anyhow::anyhow!("Unknown X11 screen"))?;
    let atom =
        |name: &[u8]| -> anyhow::Result<u32> { Ok(conn.intern_atom(false, name)?.reply()?.atom) };
    let owner = atom(format!("_NET_WM_CM_S{screen}").as_bytes())?;
    let composited = conn.get_selection_owner(owner)?.reply()?.owner != 0;
    let supported = conn
        .get_property(
            false,
            root,
            atom(b"_NET_SUPPORTED")?,
            AtomEnum::ATOM,
            0,
            4096,
        )?
        .reply()?;
    let supported: Vec<_> = supported.value32().into_iter().flatten().collect();
    let opacity_atom = atom(b"_NET_WM_WINDOW_OPACITY")?;
    let blur_atom = atom(b"_KDE_NET_WM_BLUR_BEHIND_REGION")?;
    let caps = Capabilities {
        opacity: composited && supported.contains(&opacity_atom),
        blur: composited && supported.contains(&blur_atom),
    };
    // _NET_WM_WINDOW_OPACITY fades text and icons as well as the background.
    // Kelowa's slider controls the backplate instead, so clear any previous
    // property left by an older Kelowa process.
    conn.delete_property(window, opacity_atom)?.check()?;
    if caps.blur && blur {
        conn.change_property32(
            PropMode::REPLACE,
            window,
            blur_atom,
            AtomEnum::CARDINAL,
            &[],
        )?
        .check()?;
    } else {
        conn.delete_property(window, blur_atom)?.check()?;
    }
    Ok(caps)
}

#[cfg(target_os = "linux")]
fn wayland_blur() -> anyhow::Result<bool> {
    use wayland_client::globals::{GlobalListContents, registry_queue_init};
    use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, protocol::wl_registry};
    use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1 as fx;
    #[derive(Default)]
    struct Probe(bool);
    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Probe {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }
    impl Dispatch<fx::ExtBackgroundEffectManagerV1, ()> for Probe {
        fn event(
            state: &mut Self,
            _: &fx::ExtBackgroundEffectManagerV1,
            event: fx::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let fx::Event::Capabilities {
                flags: WEnum::Value(flags),
            } = event
            {
                state.0 = flags.contains(fx::Capability::Blur);
            }
        }
    }
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Probe>(&conn)?;
    if let Ok(_manager) =
        globals.bind::<fx::ExtBackgroundEffectManagerV1, _, _>(&queue.handle(), 1..=1, ())
    {
        let mut probe = Probe::default();
        queue.roundtrip(&mut probe)?;
        return Ok(probe.0);
    }
    Ok(globals.contents().with_list(|list| {
        list.iter()
            .any(|g| g.interface == "org_kde_kwin_blur_manager")
    }))
}

#[cfg(not(target_os = "linux"))]
pub fn configure(_: Target, _: u8, _: bool) -> anyhow::Result<Capabilities> {
    Ok(Capabilities::default())
}
