/**
 * Shared draggable header builder for floating observatory tool windows.
 */

import { t } from "../i18n.js";

const BASE_FLOATING_Z_INDEX = 20;
let topFloatingZIndex = BASE_FLOATING_Z_INDEX;
const focusBoundContainers = new WeakSet<HTMLElement>();

export function updateFloatingTitleBar(container: HTMLElement, titleText: string): void {
  const bar = container.querySelector(".floating-titlebar");
  if (!bar) {
    return;
  }
  const titleSpan = bar.querySelector("span");
  if (titleSpan) {
    titleSpan.textContent = titleText;
  }
  const closeBtn = bar.querySelector(".floating-close") as HTMLButtonElement | null;
  if (closeBtn) {
    closeBtn.title = t("ui.omega_plane.close");
    closeBtn.setAttribute("aria-label", t("ui.omega_plane.close"));
  }
}

/**
 * Raises a floating window above sibling `.floating-window` panels.
 */
export function bringFloatingWindowToFront(container: HTMLElement): void {
  topFloatingZIndex += 1;
  container.style.zIndex = String(topFloatingZIndex);
}

/**
 * Creates a draggable title bar with a close button for a `.floating-window` element.
 */
export function createFloatingTitleBar(
  container: HTMLElement,
  titleText: string,
  onClose: () => void,
): HTMLElement {
  if (!focusBoundContainers.has(container)) {
    focusBoundContainers.add(container);
    container.addEventListener("pointerdown", () => {
      bringFloatingWindowToFront(container);
    });
  }

  const titleBar = document.createElement("div");
  titleBar.className = "floating-titlebar";

  const title = document.createElement("span");
  title.textContent = titleText;

  const closeBtn = document.createElement("button");
  closeBtn.type = "button";
  closeBtn.className = "floating-close";
  closeBtn.textContent = "×";
  closeBtn.title = t("ui.omega_plane.close");
  closeBtn.setAttribute("aria-label", t("ui.omega_plane.close"));
  closeBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    onClose();
  });

  titleBar.append(title, closeBtn);

  let dragging = false;
  let offsetX = 0;
  let offsetY = 0;

  titleBar.addEventListener("pointerdown", (e) => {
    if ((e.target as HTMLElement).closest("button")) {
      return;
    }
    dragging = true;
    const rect = container.getBoundingClientRect();
    offsetX = e.clientX - rect.left;
    offsetY = e.clientY - rect.top;
    container.style.right = "auto";
    container.style.bottom = "auto";
    container.style.left = `${rect.left}px`;
    container.style.top = `${rect.top}px`;
    titleBar.setPointerCapture(e.pointerId);
  });

  titleBar.addEventListener("pointermove", (e) => {
    if (!dragging) {
      return;
    }
    const maxX = Math.max(0, window.innerWidth - container.offsetWidth);
    const maxY = Math.max(0, window.innerHeight - container.offsetHeight);
    const nx = Math.max(0, Math.min(maxX, e.clientX - offsetX));
    const ny = Math.max(0, Math.min(maxY, e.clientY - offsetY));
    container.style.left = `${nx}px`;
    container.style.top = `${ny}px`;
  });

  const stopDrag = (): void => {
    dragging = false;
  };
  titleBar.addEventListener("pointerup", stopDrag);
  titleBar.addEventListener("pointercancel", stopDrag);

  return titleBar;
}
