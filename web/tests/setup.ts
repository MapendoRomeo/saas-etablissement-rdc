import "@testing-library/jest-dom/vitest";
import { cleanup, configure } from "@testing-library/react";
import { afterEach, vi } from "vitest";
import { reinitialiserRafraichissements } from "@/lib/auth/rafraichissement";

// Un écran qui enchaîne plusieurs lectures dépasse la seconde par défaut quand
// les fichiers tournent en parallèle ; voir aussi `testTimeout`.
configure({ asyncUtilTimeout: 5_000 });

vi.mock("next/navigation", () => import("./aide/navigation"));

afterEach(() => {
  cleanup();
  // Les échanges de jetons sont partagés par processus : un test ne doit pas
  // recevoir la réponse simulée d'un autre.
  reinitialiserRafraichissements();
});

// API absentes de jsdom utilisées par Radix UI (sélecteurs, cases, menus). Les
// tests des relais serveur tournent sous Node, sans DOM.
if (typeof Element !== "undefined") {
  Element.prototype.hasPointerCapture ??= () => false;
  Element.prototype.setPointerCapture ??= () => {};
  Element.prototype.releasePointerCapture ??= () => {};
  Element.prototype.scrollIntoView ??= () => {};
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
}
