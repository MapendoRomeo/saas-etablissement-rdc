import { screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ModifierEleve } from "@/features/eleves/modifier-eleve";
import { NouvelEleve } from "@/features/eleves/nouvel-eleve";
import { OperationEnLot } from "@/features/eleves/operation-en-lot";
import { rendreEcran, simulerApi } from "../aide/ecran";

afterEach(() => vi.unstubAllGlobals());

/** Les listes masquent ces boutons ; une adresse tapée ou partagée reste. */
describe("pages d'écriture ouvertes par leur adresse", () => {
  it.each([
    ["/eleves/nouveau", <NouvelEleve key="nouveau" />],
    ["/eleves/e-1/modifier", <ModifierEleve key="modifier" id="e-1" />],
    [
      "/eleves/inscriptions/lot",
      <OperationEnLot key="lot" operation="reinscription" />,
    ],
    [
      "/eleves/inscriptions/lot?operation=changement",
      <OperationEnLot key="changement" operation="changement" />,
    ],
  ])("refuse %s à qui ne fait que consulter", (url, ecran) => {
    const appels = simulerApi({});
    rendreEcran(ecran, {
      url,
      session: { permissions: ["student.read", "enrollment.read"] },
    });
    expect(
      screen.getByText("Vous n'avez pas accès à cette page"),
    ).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(appels).not.toHaveBeenCalled();
  });
});
