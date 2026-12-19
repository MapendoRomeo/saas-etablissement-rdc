import { afterEach, describe, expect, it, vi } from "vitest";
import { purgerCachesLocaux } from "@/lib/auth/cache-local";
import {
  CLE_SELECTION,
  effacerSelection,
  enregistrerSelection,
  lireSelection,
} from "@/lib/auth/selection";

/**
 * Sélection courte en `sessionStorage` et purge des caches locaux (US-02-04,
 * UX-AUTH-02) : échéance client, contenus corrompus ou expirés effacés, seules
 * les clés applicatives préfixées (`saas.`, `tenant:`) sont purgées.
 */

afterEach(() => {
  vi.useRealTimers();
  window.localStorage.clear();
  window.sessionStorage.clear();
});

function donneesSelection() {
  return {
    selection_ticket: "ticket-selection-test",
    selection_expires_in: 300,
    user_id: "u-1",
    email: "directeur@ecole.rdc",
    memberships: [
      { membership_id: "m-1", tenant_id: "t-1", tenant_name: "École Alpha" },
    ],
  };
}

describe("selection locale (US-02-04)", () => {
  it("enregistre une sélection avec échéance et la relit avant expiration", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-12-19T10:00:00Z"));

    enregistrerSelection(donneesSelection());

    const selection = lireSelection();
    expect(selection).not.toBeNull();
    expect(selection?.selection_ticket).toBe("ticket-selection-test");
    expect(selection?.expire_le).toBe(Date.now() + 300_000);
    expect(selection?.user_id).toBe("u-1");
    expect(selection?.email).toBe("directeur@ecole.rdc");
    expect(selection?.memberships).toHaveLength(1);
  });

  it("ignore et efface une sélection expirée", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-12-19T10:00:00Z"));
    enregistrerSelection(donneesSelection());

    vi.advanceTimersByTime(300_001);

    expect(lireSelection()).toBeNull();
    expect(window.sessionStorage.getItem(CLE_SELECTION)).toBeNull();
  });

  it("ignore et efface un contenu corrompu ou incomplet", () => {
    window.sessionStorage.setItem(CLE_SELECTION, "{ pas du json");
    expect(lireSelection()).toBeNull();
    expect(window.sessionStorage.getItem(CLE_SELECTION)).toBeNull();

    window.sessionStorage.setItem(
      CLE_SELECTION,
      JSON.stringify({
        selection_ticket: "ticket-selection-test",
        expire_le: Date.now() + 1_000,
      }),
    );
    expect(lireSelection()).toBeNull();
    expect(window.sessionStorage.getItem(CLE_SELECTION)).toBeNull();

    window.sessionStorage.setItem(CLE_SELECTION, "null");
    expect(lireSelection()).toBeNull();
    expect(window.sessionStorage.getItem(CLE_SELECTION)).toBeNull();
  });

  it("efface explicitement la sélection", () => {
    enregistrerSelection(donneesSelection());
    expect(lireSelection()).not.toBeNull();
    effacerSelection();
    expect(window.sessionStorage.getItem(CLE_SELECTION)).toBeNull();
    expect(lireSelection()).toBeNull();
  });
});

describe("purge des caches locaux (US-02-04)", () => {
  it("ne supprime que les clés applicatives préfixées dans les deux stockages", () => {
    window.localStorage.setItem("saas.brouillon", "1");
    window.localStorage.setItem("tenant:eleves", "2");
    window.localStorage.setItem("autre.outil", "3");
    window.sessionStorage.setItem("saas.selection", "x");
    window.sessionStorage.setItem("tenant:filtre", "y");
    window.sessionStorage.setItem("preference", "z");

    purgerCachesLocaux();

    expect(window.localStorage.getItem("saas.brouillon")).toBeNull();
    expect(window.localStorage.getItem("tenant:eleves")).toBeNull();
    expect(window.localStorage.getItem("autre.outil")).toBe("3");
    expect(window.sessionStorage.getItem("saas.selection")).toBeNull();
    expect(window.sessionStorage.getItem("tenant:filtre")).toBeNull();
    expect(window.sessionStorage.getItem("preference")).toBe("z");
  });
});
