const nav = document.querySelector<HTMLElement>("[data-site-nav]");
const menu = document.querySelector<HTMLElement>("[data-menu]");
const menuButton =
  document.querySelector<HTMLButtonElement>("[data-menu-toggle]");

function closeMenu() {
  menu?.removeAttribute("data-open");
  menuButton?.setAttribute("aria-expanded", "false");
  menuButton?.setAttribute("aria-label", "Open navigation");
  document.body.removeAttribute("data-menu-open");
}

menuButton?.addEventListener("click", () => {
  const open = menuButton.getAttribute("aria-expanded") !== "true";
  menu?.toggleAttribute("data-open", open);
  menuButton.setAttribute("aria-expanded", String(open));
  menuButton.setAttribute(
    "aria-label",
    open ? "Close navigation" : "Open navigation",
  );
  document.body.toggleAttribute("data-menu-open", open);
});
menu
  ?.querySelectorAll("a")
  .forEach((link) => link.addEventListener("click", closeMenu));
document.addEventListener("keydown", (event) => {
  if (
    event.key === "Escape" &&
    menuButton?.getAttribute("aria-expanded") === "true"
  ) {
    closeMenu();
    menuButton.focus();
  }
});
window.addEventListener("resize", () => {
  if (innerWidth > 820) closeMenu();
});
const updateNav = () => nav?.toggleAttribute("data-scrolled", scrollY > 12);
updateNav();
window.addEventListener("scroll", updateNav, { passive: true });

document
  .querySelectorAll<HTMLElement>("[data-preview-group]")
  .forEach((group) => {
    const name = group.dataset.previewGroup;
    group
      .querySelectorAll<HTMLButtonElement>("[data-preview]")
      .forEach((button) => {
        button.addEventListener("click", () => {
          group
            .querySelectorAll<HTMLButtonElement>("[data-preview]")
            .forEach((item) => {
              const active = item === button;
              item.classList.toggle("is-active", active);
              item.setAttribute("aria-pressed", String(active));
            });
          document
            .querySelector(`[data-stack="${name}"]`)
            ?.querySelectorAll<HTMLElement>("[data-panel]")
            .forEach((panel) => {
              const active = panel.dataset.panel === button.dataset.preview;
              panel.classList.toggle("is-active", active);
              panel.setAttribute("aria-hidden", String(!active));
            });
        });
      });
  });

document
  .querySelectorAll<HTMLButtonElement>("[data-copy]")
  .forEach((button) => {
    button.addEventListener("click", async () => {
      const status = button
        .closest(".download__layout,.commands")
        ?.querySelector<HTMLElement>("[data-copy-status]");
      try {
        await navigator.clipboard.writeText(button.dataset.copy || "");
        if (status) status.textContent = "Copied to clipboard.";
        button.textContent = "Copied";
        setTimeout(() => {
          button.textContent = "Copy";
        }, 1400);
      } catch {
        if (status)
          status.textContent = "Could not copy. Select the command manually.";
      }
    });
  });

const video = document.querySelector<HTMLVideoElement>("[data-video]");
if (video && "IntersectionObserver" in window) {
  new IntersectionObserver((entries) => {
    entries.forEach((entry) => {
      if (!entry.isIntersecting) video.pause();
    });
  }).observe(video);
}
document.addEventListener("visibilitychange", () => {
  if (document.hidden) video?.pause();
});

if (
  "IntersectionObserver" in window &&
  !matchMedia("(prefers-reduced-motion: reduce)").matches
) {
  const observer = new IntersectionObserver(
    (entries) =>
      entries.forEach((entry) => {
        if (!entry.isIntersecting) return;
        const element = entry.target as HTMLElement;
        element.animate(
          [
            { opacity: 0.65, transform: "translateY(12px)" },
            { opacity: 1, transform: "translateY(0)" },
          ],
          { duration: 560, easing: "cubic-bezier(.2,.8,.2,1)" },
        );
        observer.unobserve(element);
      }),
    { threshold: 0.16 },
  );
  document
    .querySelectorAll<HTMLElement>(
      ".section-heading h2,.editorial__copy h2,.footer-top h2",
    )
    .forEach((element) => observer.observe(element));
}
