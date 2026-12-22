/**
 * Floating "About" window displaying the active build version, MIT license,
 * and scientific/historical contributor credits.
 */

import { t } from "../i18n.js";
import { createFloatingTitleBar, updateFloatingTitleBar } from "./floatingWindow.js";

export interface AboutWindowController {
  refresh: () => void;
  refreshLocale: () => void;
}

const CREDIT_KEYS = [
  "ui.about.credit_v0",
  "ui.about.credit_v1",
  "ui.about.credit_v2",
  "ui.about.credit_v3",
] as const;

export function mountAboutWindow(
  container: HTMLElement,
  onClose: () => void,
  getVersion: () => string,
): AboutWindowController {
  container.replaceChildren();
  container.setAttribute("role", "dialog");
  container.setAttribute("aria-modal", "false");

  const titleBar = createFloatingTitleBar(container, t("ui.about.title"), onClose);
  const titleSpan = titleBar.querySelector("span");
  if (titleSpan) {
    titleSpan.id = "about-window-title";
    container.setAttribute("aria-labelledby", titleSpan.id);
  }

  const body = document.createElement("div");
  body.className = "floating-body about-body";

  const heading = document.createElement("h3");
  heading.className = "about-app-name";

  const tagline = document.createElement("p");
  tagline.className = "about-tagline";

  const metaList = document.createElement("dl");
  metaList.className = "about-meta-list";

  const versionDt = document.createElement("dt");
  const versionDd = document.createElement("dd");
  versionDd.dataset.testid = "about-version";

  const licenseDt = document.createElement("dt");
  const licenseDd = document.createElement("dd");
  licenseDd.dataset.testid = "about-license";

  metaList.append(versionDt, versionDd, licenseDt, licenseDd);

  const creditsHeading = document.createElement("h4");
  creditsHeading.className = "about-section-title";

  const creditsList = document.createElement("ul");
  creditsList.className = "about-credits-list";
  const creditItems = CREDIT_KEYS.map(() => {
    const li = document.createElement("li");
    creditsList.append(li);
    return li;
  });

  body.append(heading, tagline, metaList, creditsHeading, creditsList);
  container.append(titleBar, body);

  const renderContent = (): void => {
    updateFloatingTitleBar(container, t("ui.about.title"));
    heading.textContent = t("ui.app.title");
    tagline.textContent = t("ui.about.tagline");

    const ver = getVersion().trim() || "—";
    versionDt.textContent = t("ui.about.version_label");
    versionDd.textContent = t("ui.about.version_value", { version: ver });

    licenseDt.textContent = t("ui.about.license_label");
    licenseDd.textContent = t("ui.about.license_value");

    creditsHeading.textContent = t("ui.about.credits_heading");
    CREDIT_KEYS.forEach((key, idx) => {
      creditItems[idx].textContent = t(key);
    });
  };

  renderContent();

  return {
    refresh: renderContent,
    refreshLocale: renderContent,
  };
}
