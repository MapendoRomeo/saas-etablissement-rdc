import * as React from "react";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { MenuActions } from "@/components/patterns/menu-actions";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";
import { Sheet, SheetContent } from "@/components/ui/sheet";

type Fenetre = { ouvert: boolean; surChangement: (ouvert: boolean) => void };

const FENETRES: Record<string, React.ComponentType<Fenetre>> = {
  dialogue: ({ ouvert, surChangement }) => (
    <Dialog open={ouvert} onOpenChange={surChangement}>
      <DialogContent aria-describedby={undefined}>
        <DialogTitle>Vérifier le lien</DialogTitle>
        <input autoFocus aria-label="Motif" />
      </DialogContent>
    </Dialog>
  ),
  panneau: ({ ouvert, surChangement }) => (
    <Sheet open={ouvert} onOpenChange={surChangement}>
      <SheetContent titre="Modifier la dépense" />
    </Sheet>
  ),
  confirmation: ({ ouvert, surChangement }) => (
    <ConfirmDialog
      open={ouvert}
      onOpenChange={surChangement}
      title="Annuler la facture"
      description="La facture ne sera plus due."
      confirmLabel="Annuler la facture"
      onConfirm={() => surChangement(false)}
    />
  ),
};

/** Comme nos écrans : la fenêtre s'ouvre par un état, sans déclencheur Radix. */
function Ecran({ Fenetre }: { Fenetre: React.ComponentType<Fenetre> }) {
  const [ouvert, setOuvert] = React.useState(false);
  return (
    <>
      <button type="button" onClick={() => setOuvert(true)}>
        Ouvrir
      </button>
      <MenuActions
        libelle="Autres actions"
        actions={[{ libelle: "Depuis le menu", surChoix: () => setOuvert(true) }]}
      />
      <Fenetre ouvert={ouvert} surChangement={setOuvert} />
    </>
  );
}

describe.each(Object.keys(FENETRES))("retour du focus : %s", (nom) => {
  const Fenetre = FENETRES[nom]!;
  const fenetre = () =>
    screen.findByRole(nom === "confirmation" ? "alertdialog" : "dialog");

  it("rend le focus au bouton qui l'a ouverte", async () => {
    const user = userEvent.setup();
    render(<Ecran Fenetre={Fenetre} />);
    const bouton = screen.getByRole("button", { name: "Ouvrir" });
    await user.click(bouton);
    await fenetre();
    expect(bouton).not.toHaveFocus();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(bouton).toHaveFocus());
  });

  it("rend le focus au bouton du menu, pas à l'entrée disparue", async () => {
    const user = userEvent.setup();
    render(<Ecran Fenetre={Fenetre} />);
    const menu = screen.getByRole("button", { name: "Autres actions" });
    await user.click(menu);
    await user.click(
      await screen.findByRole("menuitem", { name: "Depuis le menu" }),
    );
    await fenetre();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(menu).toHaveFocus());
  });
});

describe("retour du focus sans déclencheur", () => {
  function Suppression() {
    const [ouvert, setOuvert] = React.useState(false);
    const [presente, setPresente] = React.useState(true);
    return (
      <main id="contenu" tabIndex={-1}>
        {presente ? (
          <button type="button" onClick={() => setOuvert(true)}>
            Supprimer
          </button>
        ) : null}
        <ConfirmDialog
          open={ouvert}
          onOpenChange={setOuvert}
          title="Supprimer la salle"
          description="Cette salle ne sera plus proposée."
          confirmLabel="Supprimer la salle"
          onConfirm={() => {
            setPresente(false);
            setOuvert(false);
          }}
        />
      </main>
    );
  }

  it("va au contenu quand la ligne supprimée a emporté son bouton", async () => {
    const user = userEvent.setup();
    render(<Suppression />);
    await user.click(screen.getByRole("button", { name: "Supprimer" }));
    await user.click(
      await screen.findByRole("button", { name: "Supprimer la salle" }),
    );
    await waitFor(() => expect(screen.getByRole("main")).toHaveFocus());
  });
});
