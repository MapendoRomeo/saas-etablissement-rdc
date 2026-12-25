import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "@testing-library/react";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Coque } from "@/components/shell/coque";
import { initiales } from "@/components/shell/menu-compte";
import { EVENEMENT_SESSION_EXPIREE } from "@/lib/api/client";
import { naviguerVers } from "@/lib/navigation";
import { useAnnee, useSession } from "@/lib/session";
import { allerA } from "../aide/navigation";
import { sessionDeTest, simulerApi } from "../aide/ecran";

vi.mock("@/lib/navigation", async (original) => ({
  ...(await original<typeof import("@/lib/navigation")>()),
  naviguerVers: vi.fn(),
}));

const DIRECTEUR = sessionDeTest({
  permissions: ["user.read", "role.read", "audit.read", "academic.class.read"],
});
const ANNEES = {
  corps: {
    items: [
      { id: "a-2026", name: "2026-2027", status: "active" },
      { id: "a-2025", name: "2025-2026", status: "closed" },
    ],
  },
};

function Ecran() {
  const { user } = useSession();
  const { annee, lectureSeule } = useAnnee();
  return (
    <CorpsPage>
      <EntetePage titre="Utilisateurs" />
      <p>{`${user.email} · ${annee?.name} · ${lectureSeule ? "lecture" : "écriture"}`}</p>
    </CorpsPage>
  );
}

beforeEach(() => {
  window.localStorage.clear();
  allerA("/administration/utilisateurs");
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.mocked(naviguerVers).mockClear();
});

describe("coque de l'application", () => {
  it("affiche l'écran, le contexte et la section active", async () => {
    simulerApi({
      "GET /me": { corps: DIRECTEUR },
      "GET /academics/years": ANNEES,
    });
    render(
      <Coque>
        <Ecran />
      </Coque>,
    );

    expect(
      await screen.findByText("direction@ecole.test · 2026-2027 · écriture"),
    ).toBeInTheDocument();
    expect(screen.getByRole("main")).toContainElement(
      screen.getByRole("heading", { level: 1, name: "Utilisateurs" }),
    );
    const navigation = screen.getByRole("navigation", {
      name: "Navigation principale",
    });
    expect(
      within(navigation).getByRole("link", { name: "Utilisateurs" }),
    ).toHaveAttribute("aria-current", "page");
    expect(
      within(navigation).getByRole("button", { name: "Administration" }),
    ).toHaveAttribute("aria-expanded", "true");
    expect(
      screen.getByRole("button", { name: /Institut Lumière, Année 2026-2027/ }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Aller au contenu" }),
    ).toHaveAttribute("href", "#contenu");
  });

  it("situe une fiche dans sa section et ramène à l'écran parent", async () => {
    simulerApi({
      "GET /me": { corps: DIRECTEUR },
      "GET /academics/years": ANNEES,
    });
    allerA("/administration/utilisateurs/u-9");
    render(
      <Coque>
        <CorpsPage>
          <EntetePage
            titre="Grâce Kalala"
            parent={{ href: "/administration/utilisateurs", libelle: "Utilisateurs" }}
          />
        </CorpsPage>
      </Coque>,
    );
    const fil = await screen.findByRole("navigation", { name: "Fil d'Ariane" });
    expect(within(fil).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
      "Administration",
      "Utilisateurs",
    ]);
    expect(within(fil).getByRole("link", { name: "Utilisateurs" })).toHaveAttribute(
      "href",
      "/administration/utilisateurs",
    );
  });

  it("ouvre chaque écran à neuf, mais le garde quand seuls ses filtres changent", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /me": { corps: DIRECTEUR },
      "GET /academics/years": ANNEES,
    });
    render(
      <Coque>
        <input aria-label="Montant" />
      </Coque>,
    );
    await user.type(await screen.findByLabelText("Montant"), "25");
    act(() => allerA("/administration/utilisateurs?status=active"));
    expect(screen.getByLabelText("Montant")).toHaveValue("25");
    act(() => allerA("/administration/audit"));
    expect(screen.getByLabelText("Montant")).toHaveValue("");
  });

  it("change d'année, la porte dans l'URL et signale la lecture seule", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /me": { corps: DIRECTEUR },
      "GET /academics/years": ANNEES,
    });
    render(
      <Coque>
        <Ecran />
      </Coque>,
    );
    await user.click(
      await screen.findByRole("button", { name: /Contexte de travail/ }),
    );
    await user.click(
      await screen.findByRole("menuitemradio", { name: /2025-2026/ }),
    );

    expect(
      await screen.findByText("direction@ecole.test · 2025-2026 · lecture"),
    ).toBeInTheDocument();
    expect(window.location.search).toBe("?annee=a-2025");
    expect(window.localStorage.getItem("saas.annee.t-1")).toBe("a-2025");
    expect(
      screen.getByText(/L'année 2025-2026 est clôturée/),
    ).toBeInTheDocument();
  });

  it("renvoie à la connexion, avec retour, quand aucune session n'existe", async () => {
    simulerApi({
      "GET /me": {
        statut: 401,
        corps: { code: "SESSION_INVALID", message: "…", details: [] },
      },
    });
    render(
      <Coque>
        <Ecran />
      </Coque>,
    );
    await waitFor(() =>
      expect(naviguerVers).toHaveBeenCalledWith(
        "/connexion?retour=%2Fadministration%2Futilisateurs",
      ),
    );
    expect(screen.queryByRole("main")).not.toBeInTheDocument();
  });

  it("garde l'écran et propose de se reconnecter si la session expire", async () => {
    let active = true;
    simulerApi({
      "GET /me": () =>
        active
          ? { corps: DIRECTEUR }
          : {
              statut: 401,
              corps: { code: "SESSION_INVALID", message: "…", details: [] },
            },
      "GET /academics/years": ANNEES,
    });
    render(
      <Coque>
        <Ecran />
      </Coque>,
    );
    await screen.findByText(/écriture/);

    active = false;
    act(() => {
      window.dispatchEvent(new CustomEvent(EVENEMENT_SESSION_EXPIREE));
    });
    expect(
      await screen.findByRole("dialog", { name: "Votre session a expiré" }),
    ).toBeInTheDocument();
    expect(screen.getByText(/direction@ecole.test/)).toBeInTheDocument();
    expect(naviguerVers).not.toHaveBeenCalled();

    // Reconnecté dans un autre onglet : au retour, le dialogue se referme.
    active = true;
    act(() => {
      document.dispatchEvent(new Event("visibilitychange"));
    });
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
  });

  it("explique un accès refusé sans rendre l'écran", async () => {
    allerA("/administration/audit");
    simulerApi({ "GET /me": { corps: sessionDeTest() } });
    render(
      <Coque>
        <Ecran />
      </Coque>,
    );
    expect(
      await screen.findByRole("heading", {
        name: "Vous n'avez pas accès à cette page",
      }),
    ).toBeInTheDocument();
    expect(screen.getByText(/Votre rôle \(Directeur\)/)).toBeInTheDocument();
    expect(
      screen.queryByRole("heading", { name: "Utilisateurs" }),
    ).not.toBeInTheDocument();
  });

  it("change d'établissement depuis le contexte de travail", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /me": { corps: DIRECTEUR },
      "GET /academics/years": ANNEES,
    });
    render(
      <Coque>
        <Ecran />
      </Coque>,
    );
    await user.click(
      await screen.findByRole("button", { name: /Contexte de travail/ }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Changer d'établissement" }),
    );
    expect(naviguerVers).toHaveBeenCalledWith("/connexion/etablissement");
  });

  it("déconnecte : session révoquée, caches locaux purgés, retour à la connexion", async () => {
    const user = userEvent.setup();
    window.localStorage.setItem("saas.brouillon", "ancien");
    window.localStorage.setItem("autre.outil", "conserve");
    window.sessionStorage.setItem("tenant:filtre", "ancien");
    const appels = simulerApi({
      "GET /me": { corps: DIRECTEUR },
      "GET /academics/years": ANNEES,
      "POST /api/auth/logout": { corps: { deconnecte: true } },
    });
    render(
      <Coque>
        <Ecran />
      </Coque>,
    );
    await user.click(
      await screen.findByRole("button", { name: /^Compte de Jean Mukendi/ }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Se déconnecter" }),
    );
    await waitFor(() =>
      expect(naviguerVers).toHaveBeenCalledWith("/connexion"),
    );
    expect(appels.mock.lastCall?.[0]).toMatchObject({
      methode: "POST",
      chemin: "/api/auth/logout",
    });
    expect(window.localStorage.getItem("saas.brouillon")).toBeNull();
    expect(window.localStorage.getItem("autre.outil")).toBe("conserve");
    expect(window.sessionStorage.getItem("tenant:filtre")).toBeNull();
  });

  it("cherche écrans et élèves au clavier depuis n'importe quel écran", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /me": { corps: DIRECTEUR },
      "GET /academics/years": ANNEES,
    });
    render(
      <Coque>
        <Ecran />
      </Coque>,
    );
    await screen.findByText(/écriture/);
    await user.keyboard("{Control>}k{/Control}");
    const champ = await screen.findByRole("combobox", { name: /Rechercher/ });
    expect(champ).toHaveFocus();
    await user.type(champ, "audit");
    expect(screen.getAllByRole("option")).toHaveLength(1);
    // Sans `student.read`, aucune recherche d'élève n'est envoyée.
    expect(
      appels.mock.calls.some(([appel]) => appel.chemin === "/students"),
    ).toBe(false);
    await user.keyboard("{Enter}");
    expect(window.location.pathname).toBe("/administration/audit");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("mémorise l'apparence choisie sur cet appareil", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /me": { corps: DIRECTEUR },
      "GET /academics/years": ANNEES,
    });
    render(
      <Coque>
        <Ecran />
      </Coque>,
    );
    await user.click(
      await screen.findByRole("button", { name: /^Compte de Jean Mukendi/ }),
    );
    await user.click(
      await screen.findByRole("menuitemradio", { name: "Sombre" }),
    );
    expect(document.documentElement).toHaveAttribute("data-theme", "sombre");
    expect(window.localStorage.getItem("apparence")).toBe("sombre");
    await user.click(
      screen.getByRole("menuitemradio", { name: "Comme l'appareil" }),
    );
    expect(document.documentElement).not.toHaveAttribute("data-theme");
    expect(window.localStorage.getItem("apparence")).toBeNull();
  });

  it("propose de réessayer si le service est indisponible", async () => {
    const user = userEvent.setup();
    let panne = true;
    simulerApi({
      "GET /me": () =>
        panne
          ? {
              statut: 500,
              corps: {
                code: "INTERNAL_ERROR",
                message: "…",
                details: [],
                request_id: "req_1",
              },
            }
          : { corps: DIRECTEUR },
      "GET /academics/years": ANNEES,
    });
    render(
      <Coque>
        <Ecran />
      </Coque>,
    );
    expect(await screen.findByText("req_1")).toBeInTheDocument();
    panne = false;
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(await screen.findByText(/écriture/)).toBeInTheDocument();
  });

  it("prévient hors connexion puis au retour du réseau", async () => {
    simulerApi({
      "GET /me": { corps: DIRECTEUR },
      "GET /academics/years": ANNEES,
    });
    render(
      <Coque>
        <Ecran />
      </Coque>,
    );
    await screen.findByText(/écriture/);
    const enLigne = vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
    act(() => void window.dispatchEvent(new Event("offline")));
    expect(screen.getByText(/Hors connexion depuis/)).toBeInTheDocument();
    enLigne.mockReturnValue(true);
    act(() => void window.dispatchEvent(new Event("online")));
    expect(screen.queryByText(/Hors connexion/)).not.toBeInTheDocument();
    enLigne.mockRestore();
  });

  it("ouvre la navigation au téléphone et la referme en changeant d'écran", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /me": { corps: DIRECTEUR },
      "GET /academics/years": ANNEES,
    });
    render(
      <Coque>
        <Ecran />
      </Coque>,
    );
    await user.click(
      await screen.findByRole("button", { name: "Ouvrir la navigation" }),
    );
    expect(
      await screen.findByRole("dialog", { name: "Navigation" }),
    ).toBeInTheDocument();
    act(() => allerA("/roles"));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
  });
});

describe("initiales", () => {
  it.each([
    ["Jean Mukendi", "JM"],
    ["direction@ecole.test", "D"],
    ["grace.kalala@ecole.test", "GK"],
  ])("%s → %s", (nom, attendu) => expect(initiales(nom)).toBe(attendu));
});
