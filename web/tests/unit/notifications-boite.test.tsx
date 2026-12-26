import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranNotifications } from "@/features/notifications/ecran";
import { rendreEcran, simulerApi } from "../aide/ecran";
import {
  ANNONCE,
  CIBLES,
  boite,
  notification,
  preferences,
} from "./notifications-jeu";

const URL_BOITE = "/notifications";
const envois = (appels: ReturnType<typeof simulerApi>, methode: string) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter((appel) => appel.methode === methode);

afterEach(() => vi.unstubAllGlobals());

describe("boîte de notifications", () => {
  // Un seul jour dans ces jeux : une seule liste, nommée par sa date.
  const LISTE = { name: "Notifications : 20 décembre 2026" };

  it("montre titre, type, date et lien, et distingue les non-lues", async () => {
    simulerApi({
      "GET /notifications": boite([
        notification(),
        notification({
          id: "n-2",
          title: "Paiement enregistré",
          type_label: "Paiement enregistré",
          link: null,
          read_at: "2026-12-21T10:00:00Z",
        }),
      ]),
    });
    rendreEcran(<EcranNotifications />, { url: URL_BOITE });

    const liste = await screen.findByRole("list", LISTE);
    const [premiere, seconde] = within(liste).getAllByRole("listitem");
    expect(
      within(premiere!).getByRole("link", {
        name: "Non lue : Bulletin de la période 1",
      }),
    ).toHaveAttribute("href", "/famille/e-1?onglet=bulletins");
    expect(premiere).toHaveTextContent("Bulletin publié");
    expect(premiere!.querySelector("time")).toHaveAttribute(
      "datetime",
      "2026-12-20T08:30:00Z",
    );
    expect(within(seconde!).queryByRole("link")).not.toBeInTheDocument();
    expect(within(seconde!).queryByRole("button")).not.toBeInTheDocument();
    // Le type n'est pas répété quand il dit la même chose que le titre.
    expect(
      within(seconde!).getAllByText("Paiement enregistré"),
    ).toHaveLength(1);
    expect(screen.getByText("1 non lue")).toBeInTheDocument();
  });

  it("groupe les messages par jour, à l'heure de Kinshasa", async () => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-24T09:00:00Z") });
    try {
      simulerApi({
        "GET /notifications": boite([
          notification({ id: "a", title: "Ce matin", created_at: "2026-12-24T06:15:00Z" }),
          // 23 h 30 en temps universel : déjà le 24 à Kinshasa.
          notification({ id: "b", title: "Juste après minuit", created_at: "2026-12-23T23:30:00Z" }),
          notification({ id: "c", title: "Hier soir", created_at: "2026-12-23T18:00:00Z" }),
          notification({ id: "d", title: "Dimanche", created_at: "2026-12-20T08:30:00Z" }),
        ]),
      });
      rendreEcran(<EcranNotifications />, { url: URL_BOITE });
      const aujourdhui = await screen.findByRole("region", {
        name: "Aujourd'hui",
      });
      expect(within(aujourdhui).getAllByRole("listitem")).toHaveLength(2);
      expect(aujourdhui).toHaveTextContent("Juste après minuit");
      expect(aujourdhui).toHaveTextContent("07:15");
      expect(screen.getByRole("region", { name: "Hier" })).toHaveTextContent(
        "Hier soir",
      );
      expect(
        screen.getAllByRole("heading", { level: 2 }).map((t) => t.textContent),
      ).toEqual(["Aujourd'hui", "Hier", "20 décembre 2026"]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("marque une notification puis toutes comme lues", async () => {
    const user = userEvent.setup();
    let lues = false;
    const appels = simulerApi({
      "GET /notifications": () =>
        boite([
          notification({ read_at: lues ? "2026-12-24T10:00:00Z" : null }),
        ]),
      "POST /notifications/n-1/read": { corps: notification() },
      "POST /notifications/read-all": () => {
        lues = true;
        return { corps: { updated: 1, unread: 0 } };
      },
    });
    rendreEcran(<EcranNotifications />, { url: URL_BOITE });

    await user.click(
      await screen.findByRole("button", {
        name: "Marquer « Bulletin de la période 1 » comme lue",
      }),
    );
    await waitFor(() =>
      expect(envois(appels, "POST").map((a) => a.chemin)).toEqual([
        "/notifications/n-1/read",
      ]),
    );
    await user.click(
      screen.getByRole("button", { name: "Tout marquer comme lu" }),
    );
    expect(await screen.findByText("Tout est lu")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Tout marquer comme lu" }),
    ).not.toBeInTheDocument();
  });

  it("filtre les non-lues par l'URL et explique une liste vide", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /notifications": (appel) =>
        appel.recherche.get("unread") === "true"
          ? boite([])
          : boite([notification({ read_at: "2026-12-21T10:00:00Z" })]),
    });
    rendreEcran(<EcranNotifications />, { url: URL_BOITE });
    await screen.findByRole("list", LISTE);
    await user.click(screen.getByRole("radio", { name: "Non lues" }));
    expect(
      await screen.findByText("Aucune notification non lue."),
    ).toBeInTheDocument();
    expect(window.location.search).toBe("?vue=non-lues");
    await user.click(
      screen.getByRole("button", { name: "Voir toutes les notifications" }),
    );
    await screen.findByRole("list", LISTE);
    expect(envois(appels, "GET").length).toBeGreaterThan(1);
  });

  it("affiche l'échec avec sa référence et permet de réessayer", async () => {
    const user = userEvent.setup();
    let echec = true;
    simulerApi({
      "GET /notifications": () =>
        echec
          ? {
              statut: 500,
              corps: { code: "INTERNAL_ERROR", request_id: "req_7" },
            }
          : boite([]),
    });
    rendreEcran(<EcranNotifications />, { url: URL_BOITE });
    expect(
      await screen.findByText("Les notifications n'ont pas pu être chargées."),
    ).toBeInTheDocument();
    expect(screen.getByText(/req_7/)).toBeInTheDocument();
    echec = false;
    await user.click(screen.getByRole("button", { name: /Réessayer/ }));
    expect(
      await screen.findByText("Aucune notification pour l'instant."),
    ).toBeInTheDocument();
  });

  it("ne suit jamais un lien extérieur à l'application", async () => {
    simulerApi({
      "GET /notifications": boite([
        notification({ link: "//ailleurs.example/piege" }),
      ]),
    });
    rendreEcran(<EcranNotifications />, { url: URL_BOITE });
    const liste = await screen.findByRole("list", LISTE);
    expect(within(liste).queryByRole("link")).not.toBeInTheDocument();
  });
});

describe("préférences de notification", () => {
  const URL_PREFERENCES = "/notifications?onglet=preferences";

  it("n'offre pas de couper un type obligatoire ni un canal absent", async () => {
    simulerApi({ "GET /notifications/preferences": { corps: preferences() } });
    rendreEcran(<EcranNotifications />, { url: URL_PREFERENCES });
    await screen.findByText("Sécurité du compte");
    expect(
      screen.queryByRole("switch", { name: /Sécurité du compte/ }),
    ).not.toBeInTheDocument();
    expect(screen.getAllByText("Toujours")).toHaveLength(2);
    expect(
      screen.getByRole("switch", { name: "Retard d'un élève : Application" }),
    ).toBeChecked();
    expect(screen.queryByText("Téléphone")).not.toBeInTheDocument();
    expect(
      screen.getByText(
        "Les messages sur téléphone ne sont pas encore en service.",
      ),
    ).toBeInTheDocument();
    // Une catégorie sans type n'a pas de titre orphelin.
    expect(
      screen.queryByRole("heading", { name: "Finances" }),
    ).not.toBeInTheDocument();
  });

  it("enregistre aussitôt le seul canal modifié", async () => {
    const user = userEvent.setup();
    let email = false;
    const appels = simulerApi({
      "GET /notifications/preferences": () => {
        const corps = preferences();
        corps.items[1]!.email = email;
        return { corps };
      },
      "PUT /notifications/preferences": () => {
        email = true;
        return { corps: preferences() };
      },
    });
    rendreEcran(<EcranNotifications />, { url: URL_PREFERENCES });
    const reglage = await screen.findByRole("switch", {
      name: "Retard d'un élève : E-mail",
    });
    expect(reglage).not.toBeChecked();
    await user.click(reglage);
    await waitFor(() =>
      expect(
        screen.getByRole("switch", { name: "Retard d'un élève : E-mail" }),
      ).toBeChecked(),
    );
    expect(envois(appels, "PUT")[0]!.corps).toEqual({
      items: [{ notification_type: "attendance.late", email: true }],
    });
  });

  it("revient au réglage du serveur et l'explique après un refus", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /notifications/preferences": { corps: preferences() },
      "PUT /notifications/preferences": {
        statut: 422,
        corps: { code: "NOTIFICATION_MANDATORY", message: "Type obligatoire." },
      },
    });
    rendreEcran(<EcranNotifications />, { url: URL_PREFERENCES });
    await user.click(
      await screen.findByRole("switch", { name: "Retard d'un élève : E-mail" }),
    );
    expect(await screen.findByText("Type obligatoire.")).toBeInTheDocument();
    expect(
      screen.getByRole("switch", { name: "Retard d'un élève : E-mail" }),
    ).not.toBeChecked();
  });

  it.each([
    [false, false, "par e-mail et sur téléphone"],
    [false, true, "par e-mail"],
  ])(
    "dit quels canaux ne sont pas en service (e-mail %s, téléphone %s)",
    async (email, push, absents) => {
      simulerApi({
        "GET /notifications/preferences": {
          corps: preferences({ channels: { in_app: true, email, push } }),
        },
      });
      rendreEcran(<EcranNotifications />, { url: URL_PREFERENCES });
      expect(
        await screen.findByText(
          `Les messages ${absents} ne sont pas encore en service.`,
        ),
      ).toBeInTheDocument();
      expect(
        screen.queryByRole("switch", { name: /E-mail/ }),
      ).not.toBeInTheDocument();
    },
  );

  it("règle le téléphone type par type dès que ce canal est en service", async () => {
    const user = userEvent.setup();
    let push = true;
    const appels = simulerApi({
      "GET /notifications/preferences": () => {
        const corps = preferences({
          channels: { in_app: true, email: true, push: true },
        });
        corps.items[1]!.push = push;
        return { corps };
      },
      "PUT /notifications/preferences": () => {
        push = false;
        return { corps: preferences() };
      },
    });
    rendreEcran(<EcranNotifications />, { url: URL_PREFERENCES });
    // Même un type imposé dans l'application et par e-mail reste libre ici.
    expect(
      await screen.findByRole("switch", {
        name: "Sécurité du compte : Téléphone",
      }),
    ).toBeChecked();
    expect(screen.queryByText(/pas encore en service/)).not.toBeInTheDocument();
    await user.click(
      screen.getByRole("switch", { name: "Retard d'un élève : Téléphone" }),
    );
    await waitFor(() =>
      expect(
        screen.getByRole("switch", { name: "Retard d'un élève : Téléphone" }),
      ).not.toBeChecked(),
    );
    expect(envois(appels, "PUT")[0]!.corps).toEqual({
      items: [{ notification_type: "attendance.late", push: false }],
    });
  });

  it.each([
    { servis: ["android" as const], phrase: "que sur Android." },
    { servis: ["ios" as const], phrase: "que sur iPhone." },
    { servis: ["android" as const, "ios" as const], phrase: null },
  ])("ne promet rien aux téléphones qui ne sont pas servis : $servis", async ({
    servis,
    phrase,
  }) => {
    simulerApi({
      "GET /notifications/preferences": {
        corps: preferences({
          channels: { in_app: true, email: true, push: true },
          push_platforms: servis,
        }),
      },
    });
    rendreEcran(<EcranNotifications />, { url: URL_PREFERENCES });
    await screen.findByRole("switch", { name: "Retard d'un élève : Téléphone" });
    const debut = "Sur téléphone, les messages n'arrivent pour l'instant";
    if (phrase) {
      expect(screen.getByText(`${debut} ${phrase}`)).toBeInTheDocument();
    } else {
      expect(screen.queryByText(new RegExp(debut))).not.toBeInTheDocument();
    }
  });

  it("montre coupés les canaux qu'« Application » n'alimente plus", async () => {
    const corps = preferences({
      channels: { in_app: true, email: true, push: true },
    });
    Object.assign(corps.items[1]!, { in_app: false, email: true, push: true });
    simulerApi({ "GET /notifications/preferences": { corps } });
    rendreEcran(<EcranNotifications />, { url: URL_PREFERENCES });
    for (const canal of ["E-mail", "Téléphone"]) {
      const reglage = await screen.findByRole("switch", {
        name: `Retard d'un élève : ${canal}`,
      });
      expect(reglage).not.toBeChecked();
      expect(reglage).toBeDisabled();
    }
    expect(
      screen.getByRole("switch", { name: "Retard d'un élève : Application" }),
    ).toBeEnabled();
    expect(
      screen.getByText("Couper « Application » coupe aussi les autres canaux."),
    ).toBeInTheDocument();
  });
});

describe("annonces", () => {
  const URL_ANNONCES = "/notifications?onglet=annonces";
  const session = { permissions: ["notification.send"] };

  it("reste invisible sans la permission", async () => {
    simulerApi({ "GET /notifications": boite([]) });
    rendreEcran(<EcranNotifications />, { url: URL_ANNONCES });
    await screen.findByText("Aucune notification pour l'instant.");
    expect(
      screen.queryByRole("tab", { name: "Annonces" }),
    ).not.toBeInTheDocument();
  });

  it("exige une cible, annonce le nombre de comptes puis envoie", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /notifications/announcements": {
        corps: { items: [ANNONCE], page: 1, page_size: 25, total: 1 },
      },
      "GET /notifications/announcements/targets": { corps: CIBLES },
      "POST /notifications/announcements/preview": {
        corps: { recipient_count: 42 },
      },
      "POST /notifications/announcements": { statut: 201, corps: ANNONCE },
    });
    rendreEcran(<EcranNotifications />, { url: URL_ANNONCES, session });
    await user.click(
      await screen.findByRole("button", { name: "Écrire une annonce" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Écrire une annonce",
    });
    await user.type(
      await within(feuille).findByLabelText("Titre"),
      "Réunion des parents",
    );
    await user.type(within(feuille).getByLabelText("Message"), "Samedi à 9 h.");
    await user.click(
      within(feuille).getByRole("button", { name: "Envoyer l'annonce" }),
    );
    expect(
      (
        await within(feuille).findAllByText(
          "Choisissez au moins une classe ou un groupe.",
        )
      ).length,
    ).toBeGreaterThan(0);
    expect(
      envois(appels, "POST").filter(
        (a) => a.chemin === "/notifications/announcements",
      ),
    ).toHaveLength(0);

    await user.click(within(feuille).getByLabelText("Comptable"));
    await user.click(within(feuille).getByLabelText("1re Électronique A"));
    // Un groupe sans rapport avec une classe est retiré du choix.
    expect(
      within(feuille).queryByLabelText("Comptable"),
    ).not.toBeInTheDocument();
    expect(
      await within(feuille).findByText("42 comptes recevront cette annonce."),
    ).toBeInTheDocument();
    await user.click(
      within(feuille).getByRole("button", { name: "Envoyer l'annonce" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = envois(appels, "POST").at(-1)!;
    expect(envoi.chemin).toBe("/notifications/announcements");
    expect(envoi.corps).toEqual({
      title: "Réunion des parents",
      body: "Samedi à 9 h.",
      class_ids: ["c-a"],
      roles: [],
    });
    expect(envoi.entetes.get("Idempotency-Key")).toBeTruthy();
  });

  it("relit une annonce envoyée", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /notifications/announcements": {
        corps: { items: [ANNONCE], page: 1, page_size: 25, total: 1 },
      },
    });
    rendreEcran(<EcranNotifications />, { url: URL_ANNONCES, session });
    const tableau = await screen.findByRole("table", {
      name: "Annonces envoyées",
    });
    await user.click(
      within(tableau).getByRole("button", { name: "Réunion des parents" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Réunion des parents",
    });
    expect(within(feuille).getByText("Samedi à 9 h.")).toBeInTheDocument();
  });
});
