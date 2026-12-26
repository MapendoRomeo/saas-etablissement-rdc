import { fireEvent, act, screen, waitFor, within } from "@testing-library/react";
import { onlineManager, QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { connecter, selectionnerEtablissement } from "@/lib/api/auth";
import { EVENEMENT_SESSION_EXPIREE } from "@/lib/api/client";
import { creerClientRequetes, useLecture } from "@/lib/api/requetes";
import { purgerCachesLocaux } from "@/lib/auth/cache-local";
import { DELAI_VERROU_MS, estInactif } from "@/lib/session/inactivite";
import { FournisseurSession } from "@/lib/session/session";
import { sessionDeTest, simulerApi, type ReponsesApi } from "../aide/ecran";

/**
 * Écran de verrouillage après inactivité (UX § 15.2) : trente minutes sans geste
 * couvrent l'écran des rôles sensibles, le mot de passe l'ouvre, et rien de saisi n'est
 * perdu. Données synthétiques.
 */

const { naviguerMock } = vi.hoisted(() => ({ naviguerMock: vi.fn() }));

vi.mock("@/lib/navigation", () => ({
  naviguerVers: naviguerMock,
  urlConnexion: () => "/connexion",
}));

const DEBUT = new Date("2026-12-26T08:00:00Z");
/** Une personne par essai : le dernier geste reste aussi en mémoire. */
let MOI = { ...sessionDeTest(), idle_lock: true };
let rang = 0;

function monter(
  reponses: ReponsesApi = {},
  moi: () => object = () => MOI,
  contenu: React.ReactNode = null,
) {
  const appels = simulerApi({ "GET /me": () => ({ corps: moi() }), ...reponses });
  const client = creerClientRequetes();
  client.setDefaultOptions({ queries: { retry: false } });
  const rendu = render(
    <QueryClientProvider client={client}>
      <FournisseurSession>
        <label>
          Montant
          <input />
        </label>
        {contenu}
      </FournisseurSession>
    </QueryClientProvider>,
  );
  return { appels, ...rendu };
}

const verrou = () => screen.queryByRole("dialog", { name: "Écran verrouillé" });

/** Couche d'affichage d'une fenêtre, dite par sa classe `z-…`. */
const couche = (fenetre: Element | null) =>
  Number(/(?:^| )z-(\d+)/.exec(fenetre?.className ?? "")?.[1]);

/** Une fiche dont le formulaire repart à neuf quand sa version change. */
function Fiche() {
  const { data } = useLecture<{ version: number; nom: string }>("/fiche");
  return data ? (
    <label key={data.version}>
      Nom
      <input defaultValue={data.nom} />
    </label>
  ) : null;
}

/** Le temps passe sans que personne ne touche à rien. */
async function attendre(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true, now: DEBUT });
  rang += 1;
  MOI = { ...MOI, user: { ...MOI.user, id: `u-verrou-${rang}` } };
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  naviguerMock.mockReset();
  window.localStorage.clear();
});

describe("verrou d'inactivité", () => {
  it("couvre l'écran après trente minutes sans geste, et rend la saisie intacte", async () => {
    const user = userEvent.setup({ delay: null });
    const { appels } = monter({
      "POST /api/auth/step-up": ({ corps }) =>
        (corps as { password: string }).password === "le-bon-mot"
          ? { corps: { verified: true, expires_in: 300 } }
          : { statut: 401, corps: { code: "STEP_UP_FAILED", details: [] } },
    });
    await user.type(await screen.findByLabelText("Montant"), "125000");
    await attendre(DELAI_VERROU_MS - 60_000);
    expect(verrou()).not.toBeInTheDocument();
    await attendre(90_000);
    const ecran = await screen.findByRole("dialog", { name: "Écran verrouillé" });
    // Ce qui est dessous n'est plus atteignable, ni à la souris ni au lecteur d'écran.
    expect(screen.queryByLabelText("Montant")).toBe(
      document.querySelector("input:not(#verrou-mot-de-passe):not([hidden])"),
    );
    expect(
      screen.queryByRole("textbox", { name: "Montant" }),
    ).not.toBeInTheDocument();
    expect(ecran).toHaveTextContent("Jean Mukendi");

    const champ = within(ecran).getByLabelText(/^Mot de passe/);
    await user.click(
      within(ecran).getByRole("button", { name: "Déverrouiller" }),
    );
    expect(
      await within(ecran).findByText("Saisissez votre mot de passe."),
    ).toBeInTheDocument();
    await user.type(champ, "un-autre");
    await user.keyboard("{Enter}");
    expect(
      await within(ecran).findByText("Ce mot de passe n'est pas le bon."),
    ).toBeInTheDocument();
    expect(champ).toHaveValue("");
    await user.type(champ, "le-bon-mot");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(verrou()).not.toBeInTheDocument());
    expect(screen.getByRole("textbox", { name: "Montant" })).toHaveValue(
      "125000",
    );
    expect(
      appels.mock.calls
        .map(([appel]) => appel)
        .filter(({ chemin }) => chemin === "/api/auth/step-up")
        .map(({ corps }) => corps),
    ).toEqual([
      { password: "un-autre", action: "session.unlock" },
      { password: "le-bon-mot", action: "session.unlock" },
    ]);
  });

  it("repart de zéro à chaque geste, dans n'importe quel onglet", async () => {
    monter();
    await screen.findByLabelText("Montant");
    await attendre(DELAI_VERROU_MS - 60_000);
    fireEvent.pointerMove(window);
    await attendre(DELAI_VERROU_MS - 60_000);
    expect(verrou()).not.toBeInTheDocument();
    // Un autre onglet a été utilisé : il écrit la même clé.
    window.localStorage.setItem(`inactivite:${MOI.user.id}`, String(Date.now()));
    await attendre(DELAI_VERROU_MS - 60_000);
    expect(verrou()).not.toBeInTheDocument();
    await attendre(120_000);
    expect(verrou()).toBeInTheDocument();
  });

  it("ne se laisse pas contourner : ni geste tardif, ni page rechargée, ni bascule d'école", async () => {
    const { unmount } = monter();
    await screen.findByLabelText("Montant");
    // L'ordinateur dormait : aucune minuterie n'a tourné, le premier geste arrive tard.
    vi.setSystemTime(DEBUT.getTime() + DELAI_VERROU_MS + 60_000);
    fireEvent.pointerDown(window);
    expect(verrou()).toBeInTheDocument();
    unmount();

    monter();
    expect(
      await screen.findByRole("dialog", { name: "Écran verrouillé" }),
    ).toBeInTheDocument();

    // Changer d'école depuis une session ouverte ne prouve pas qui est là.
    const ecole = {
      membership_id: "m-2",
      tenant_id: "t-2",
      tenant_name: "École Bêta",
    };
    const ouverte = {
      selection_required: false,
      user_id: MOI.user.id,
      email: MOI.user.email,
      tenant: ecole,
      memberships: [ecole],
    };
    simulerApi({
      "POST /api/auth/select-tenant": { corps: ouverte },
      "POST /api/auth/login": { corps: ouverte },
    });
    purgerCachesLocaux();
    await selectionnerEtablissement("t-2");
    expect(estInactif(MOI.user.id)).toBe(true);
    // Se connecter avec son mot de passe, si.
    await connecter(MOI.user.email, "le-bon-mot");
    expect(estInactif(MOI.user.id)).toBe(false);
  });

  it("ne montre pas le travail d'une personne à une autre qui s'est connectée entre-temps", async () => {
    const user = userEvent.setup({ delay: null });
    let personne: object = MOI;
    monter(
      {
        "POST /api/auth/step-up": { corps: { verified: true, expires_in: 300 } },
      },
      () => personne,
    );
    await screen.findByLabelText("Montant");
    await attendre(DELAI_VERROU_MS + 30_000);
    // Un enseignant : son propre écran ne se couvre pas.
    personne = {
      ...MOI,
      idle_lock: false,
      user: { id: "u-2", email: "autre@ecole.test" },
    };
    const ecran = await screen.findByRole("dialog", { name: "Écran verrouillé" });
    await user.type(within(ecran).getByLabelText(/^Mot de passe/), "le-sien");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(naviguerMock).toHaveBeenCalledWith("/espace"));
    expect(estInactif(MOI.user.id)).toBe(true);
    // Le temps que l'accueil arrive, le travail de la première reste caché.
    fireEvent.pointerMove(window);
    expect(screen.queryByLabelText("Montant")).not.toBeInTheDocument();
  });

  it("garde la saisie même si la fiche a changé pendant l'absence", async () => {
    const user = userEvent.setup({ delay: null });
    let version = 1;
    const { appels } = monter(
      {
        "GET /fiche": () => ({ corps: { version, nom: "Mbala" } }),
        "POST /api/auth/step-up": { corps: { verified: true, expires_in: 300 } },
      },
      undefined,
      <Fiche />,
    );
    const nom = await screen.findByLabelText("Nom");
    await user.clear(nom);
    await user.type(nom, "Mbala Kasongo");
    await attendre(DELAI_VERROU_MS + 30_000);
    version = 2;
    const ecran = await screen.findByRole("dialog", { name: "Écran verrouillé" });
    await user.type(within(ecran).getByLabelText(/^Mot de passe/), "le-bon-mot");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(verrou()).not.toBeInTheDocument());
    expect(screen.getByLabelText("Nom")).toHaveValue("Mbala Kasongo");
    expect(
      appels.mock.calls.filter(([{ chemin }]) => chemin === "/fiche"),
    ).toHaveLength(1);
  });

  it("montre une session éteinte par-dessus le verrou, même éteinte avant lui", async () => {
    const user = userEvent.setup({ delay: null });
    const ouvrir = vi.fn();
    vi.stubGlobal("open", ouvrir);
    monter();
    await screen.findByLabelText("Montant");
    act(() => {
      window.dispatchEvent(new Event(EVENEMENT_SESSION_EXPIREE));
    });
    const nom = "Votre session a expiré";
    expect(await screen.findByRole("dialog", { name: nom })).toBeInTheDocument();
    await attendre(DELAI_VERROU_MS + 30_000);
    const eteinte = await screen.findByRole("dialog", { name: nom });
    const ecran = document.querySelector("[data-slot='verrou-inactivite']");
    expect(couche(ecran)).toBeGreaterThan(0);
    expect(couche(eteinte)).toBeGreaterThan(couche(ecran));
    await user.click(
      within(eteinte).getByRole("button", { name: "Nouvel onglet" }),
    );
    expect(ouvrir).toHaveBeenCalledWith("/connexion", "_blank", "noopener");
  });

  it("reste couvert, et le dit, si la session ne peut pas être relue", async () => {
    const user = userEvent.setup({ delay: null });
    let panne = false;
    monter({
      "GET /me": () =>
        panne
          ? { statut: 503, corps: { code: "SERVICE_UNAVAILABLE", details: [] } }
          : { corps: MOI },
      "POST /api/auth/step-up": { corps: { verified: true, expires_in: 300 } },
    });
    await screen.findByLabelText("Montant");
    await attendre(DELAI_VERROU_MS + 30_000);
    panne = true;
    const ecran = await screen.findByRole("dialog", { name: "Écran verrouillé" });
    await user.type(within(ecran).getByLabelText(/^Mot de passe/), "le-bon-mot");
    await user.keyboard("{Enter}");
    expect(
      await within(ecran).findByText(/Vérifiez votre connexion/),
    ).toBeInTheDocument();
    expect(verrou()).toBeInTheDocument();
  });

  it("dit d'attendre après trop d'essais, et garde l'écran si la session s'est éteinte", async () => {
    const user = userEvent.setup({ delay: null });
    let essai = 0;
    monter({
      "POST /api/auth/step-up": () => {
        essai += 1;
        return essai === 1
          ? new Response(
              JSON.stringify({ code: "TOO_MANY_ATTEMPTS", details: [] }),
              {
                status: 429,
                headers: {
                  "Content-Type": "application/json",
                  "Retry-After": "240",
                },
              },
            )
          : { statut: 401, corps: { code: "SESSION_INVALID", details: [] } };
      },
    });
    await screen.findByLabelText("Montant");
    await attendre(DELAI_VERROU_MS + 30_000);
    const ecran = await screen.findByRole("dialog", { name: "Écran verrouillé" });
    const champ = within(ecran).getByLabelText(/^Mot de passe/);
    await user.type(champ, "un-mot");
    await user.keyboard("{Enter}");
    expect(
      await within(ecran).findByText(
        "Trop d'essais. Recommencez dans 4 minutes.",
      ),
    ).toBeInTheDocument();
    await user.type(champ, "un-mot");
    await user.keyboard("{Enter}");
    const eteinte = await screen.findByRole("dialog", {
      name: "Votre session a expiré",
    });
    const couvert = document.querySelector("[data-slot='verrou-inactivite']");
    expect(couvert).not.toBeNull();
    expect(couche(eteinte)).toBeGreaterThan(couche(couvert));
  });

  it("vide la page quand la session relue au retour du réseau est celle d'un autre", async () => {
    let moi: object = { ...MOI, idle_lock: false };
    const user = userEvent.setup({ delay: null });
    monter({}, () => moi);
    await user.type(await screen.findByLabelText("Montant"), "125000");
    moi = {
      ...MOI,
      idle_lock: false,
      user: { ...MOI.user, id: "u-autre", email: "autre@ecole.cd" },
    };
    act(() => onlineManager.setOnline(false));
    await attendre(120_000);
    act(() => onlineManager.setOnline(true));
    await waitFor(() => expect(naviguerMock).toHaveBeenCalledWith("/espace"));
    expect(screen.queryByLabelText("Montant")).not.toBeInTheDocument();
  });

  it("arrête les raccourcis de la page tant que l'écran est verrouillé", async () => {
    const raccourci = vi.fn();
    window.addEventListener("keydown", raccourci);
    try {
      const user = userEvent.setup({ delay: null });
      monter();
      await user.type(await screen.findByLabelText("Montant"), "1");
      expect(raccourci).toHaveBeenCalled();
      raccourci.mockClear();
      await attendre(DELAI_VERROU_MS + 30_000);
      const ecran = await screen.findByRole("dialog", {
        name: "Écran verrouillé",
      });
      // « Ctrl+K » ouvrirait la recherche sous le verrou, qui ne répondrait plus.
      await user.click(within(ecran).getByLabelText(/^Mot de passe/));
      await user.keyboard("{Control>}k{/Control}");
      expect(raccourci).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener("keydown", raccourci);
    }
  });

  it("ne couvre pas l'écran d'un rôle ordinaire", async () => {
    monter({}, () => ({ ...MOI, idle_lock: false }));
    await screen.findByLabelText("Montant");
    await attendre(DELAI_VERROU_MS * 2);
    expect(verrou()).not.toBeInTheDocument();
  });
});
