import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Cloche } from "@/features/notifications/cloche";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { boite, notification } from "./notifications-jeu";

afterEach(() => vi.unstubAllGlobals());

describe("cloche de la barre d'outils", () => {
  it("annonce le nombre de non-lues sans charger la liste", async () => {
    const appels = simulerApi({
      "GET /notifications/count": { corps: { unread: 120 } },
    });
    rendreEcran(<Cloche />);
    const bouton = await screen.findByRole("button", {
      name: "Notifications, 120 non lues",
    });
    expect(bouton).toHaveTextContent("99+");
    expect(appels).toHaveBeenCalledTimes(1);
  });

  it("montre les derniers messages et marque celui qu'on ouvre", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /notifications/count": { corps: { unread: 1 } },
      "GET /notifications": boite([notification()]),
      "POST /notifications/n-1/read": { corps: notification() },
    });
    rendreEcran(<Cloche />);
    await user.click(
      await screen.findByRole("button", { name: "Notifications, 1 non lue" }),
    );
    const menu = await screen.findByRole("menu");
    await user.click(
      await within(menu).findByRole("menuitem", {
        // Le détail dit de quel enfant il s'agit.
        name: /Non lue : Bulletin de la période 1.*Le bulletin de Ruth/,
      }),
    );
    await waitFor(() =>
      expect(
        appels.mock.calls.some(
          ([appel]) => appel.chemin === "/notifications/n-1/read",
        ),
      ).toBe(true),
    );
    const lecture = appels.mock.calls
      .map(([appel]) => appel)
      .find((appel) => appel.chemin === "/notifications");
    expect(lecture!.recherche.get("page_size")).toBe("6");
  });

  it("reste utilisable si le compteur ou la liste échoue", async () => {
    const user = userEvent.setup();
    const panne = { statut: 500, corps: { code: "INTERNAL_ERROR" } };
    simulerApi({
      "GET /notifications/count": panne,
      "GET /notifications": panne,
    });
    rendreEcran(<Cloche />);
    await user.click(screen.getByRole("button", { name: "Notifications" }));
    expect(
      await screen.findByText("Les notifications n'ont pas pu être chargées."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("menuitem", { name: "Toutes les notifications" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("menuitem", { name: "Tout marquer comme lu" }),
    ).not.toBeInTheDocument();
  });
});
