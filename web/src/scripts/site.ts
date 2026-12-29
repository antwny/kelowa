const body = document.body;
const nav = document.querySelector<HTMLElement>("[data-site-nav]");
const menu = document.querySelector<HTMLElement>("[data-menu]");
const menuButton =
  document.querySelector<HTMLButtonElement>("[data-menu-toggle]");

function openNavigationLabel() {
  return body.dataset.navOpen || "Open navigation";
}

function closeNavigationLabel() {
  return body.dataset.navClose || "Close navigation";
}

function closeMenu() {
  menu?.removeAttribute("data-open");
  menuButton?.setAttribute("aria-expanded", "false");
  menuButton?.setAttribute("aria-label", openNavigationLabel());
  body.removeAttribute("data-menu-open");
}

menuButton?.addEventListener("click", () => {
  const open = menuButton.getAttribute("aria-expanded") !== "true";
  menu?.toggleAttribute("data-open", open);
  menuButton.setAttribute("aria-expanded", String(open));
  menuButton.setAttribute(
    "aria-label",
    open ? closeNavigationLabel() : openNavigationLabel(),
  );
  body.toggleAttribute("data-menu-open", open);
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
  .querySelectorAll<HTMLAnchorElement>("[data-lang-switch]")
  .forEach((link) => {
    link.addEventListener("click", () => {
      if (location.hash) link.hash = location.hash;
    });
  });

document
  .querySelectorAll<HTMLButtonElement>("[data-copy]")
  .forEach((button) => {
    const originalLabel = button.textContent || "";
    button.addEventListener("click", async () => {
      const status = button
        .closest(".download__layout,.commands")
        ?.querySelector<HTMLElement>("[data-copy-status]");
      try {
        await navigator.clipboard.writeText(button.dataset.copy || "");
        if (status)
          status.textContent =
            body.dataset.copiedMessage || "Copied to clipboard.";
        button.textContent = body.dataset.copiedLabel || "Copied";
        setTimeout(() => {
          button.textContent = originalLabel;
        }, 1400);
      } catch {
        if (status)
          status.textContent =
            body.dataset.copyError ||
            "Could not copy. Select the command manually.";
      }
    });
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
