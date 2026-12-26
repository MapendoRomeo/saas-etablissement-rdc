import * as React from "react";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import {
  ConfirmDialog,
  type ConfirmDialogProps,
} from "@/components/patterns/confirm-dialog";

function ControlledConfirmDialog(
  props: Omit<ConfirmDialogProps, "open" | "onOpenChange"> & {
    initialOpen?: boolean;
    onOpenChangeSpy?: (open: boolean) => void;
  },
) {
  const { initialOpen = true, onOpenChangeSpy, ...rest } = props;
  const [open, setOpen] = React.useState(initialOpen);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Rouvrir
      </button>
      <ConfirmDialog
        open={open}
        onOpenChange={(nextOpen) => {
          onOpenChangeSpy?.(nextOpen);
          setOpen(nextOpen);
        }}
        {...rest}
      />
    </>
  );
}

describe("ConfirmDialog — confirmation simple", () => {
  it("place le focus sur Annuler et confirme l'action sans fermer automatiquement", async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn();
    const onOpenChangeSpy = vi.fn();
    render(
      <ControlledConfirmDialog
        title="Supprimer l'élève"
        description="L'élève sera retiré de la liste de la classe. Cette action est réversible pendant 30 jours."
        confirmLabel="Supprimer"
        variant="destructive"
        onConfirm={onConfirm}
        onOpenChangeSpy={onOpenChangeSpy}
      />,
    );

    const dialog = await screen.findByRole("alertdialog", {
      name: "Supprimer l'élève",
    });
    expect(dialog).toHaveAccessibleDescription(
      "L'élève sera retiré de la liste de la classe. Cette action est réversible pendant 30 jours.",
    );

    const cancel = screen.getByRole("button", { name: "Annuler" });
    await waitFor(() => expect(cancel).toHaveFocus());

    const confirm = screen.getByRole("button", { name: "Supprimer" });
    expect(confirm).toHaveClass("bg-bouton-danger");
    await user.click(confirm);
    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(onOpenChangeSpy).not.toHaveBeenCalled();
  });

  it("annule sans confirmer et notifie la fermeture", async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn();
    const onOpenChangeSpy = vi.fn();
    render(
      <ControlledConfirmDialog
        title="Révoquer la session"
        description="La session sera déconnectée immédiatement."
        confirmLabel="Révoquer"
        onConfirm={onConfirm}
        onOpenChangeSpy={onOpenChangeSpy}
      />,
    );

    await user.click(
      await screen.findByRole("button", { name: "Annuler" }),
    );
    expect(onConfirm).not.toHaveBeenCalled();
    expect(onOpenChangeSpy).toHaveBeenCalledWith(false);
    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    });
  });
});

describe("ConfirmDialog — fermeture", () => {
  it("garde son dernier contenu quand l'écran a déjà oublié sa cible", () => {
    const dialogue = (montant: string | null) => (
      <ConfirmDialog
        open={montant !== null}
        onOpenChange={vi.fn()}
        title={`Encaisser ${montant ?? "0 CDF"} ?`}
        description="Le reçu sera émis."
        confirmLabel="Encaisser"
        onConfirm={vi.fn()}
      />
    );
    // Radix garde la fenêtre affichée tant qu'une animation CSS est en cours.
    const style = vi
      .spyOn(window, "getComputedStyle")
      .mockImplementation(
        () =>
          ({
            animationName: "sortie",
            display: "block",
            getPropertyValue: () => "",
          }) as unknown as CSSStyleDeclaration,
      );
    try {
      const { rerender } = render(dialogue("100 001 CDF"));
      expect(screen.getByText("Encaisser 100 001 CDF ?")).toBeInTheDocument();
      rerender(dialogue(null));
      expect(screen.queryByText("Encaisser 0 CDF ?")).not.toBeInTheDocument();
    } finally {
      style.mockRestore();
    }
  });
});

describe("ConfirmDialog — chargement et erreur", () => {
  it("désactive les boutons pendant l'appel et empêche la fermeture", async () => {
    const user = userEvent.setup();
    const onOpenChangeSpy = vi.fn();
    render(
      <ControlledConfirmDialog
        title="Publier les bulletins"
        description="26 bulletins seront publiés."
        confirmLabel="Publier"
        loading
        loadingLabel="Publication…"
        onConfirm={vi.fn()}
        onOpenChangeSpy={onOpenChangeSpy}
      />,
    );

    const cancel = await screen.findByRole("button", { name: "Annuler" });
    expect(cancel).toBeDisabled();
    expect(
      screen.getByRole("button", { name: "Publication…" }),
    ).toBeDisabled();

    await user.keyboard("{Escape}");
    expect(onOpenChangeSpy).not.toHaveBeenCalled();
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("affiche l'erreur sans fermer le dialogue", async () => {
    render(
      <ControlledConfirmDialog
        title="Supprimer l'élève"
        description="L'élève sera retiré de la liste."
        confirmLabel="Supprimer"
        error="L'élève a des notes en cours : la suppression est impossible."
        onConfirm={vi.fn()}
      />,
    );

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "L'élève a des notes en cours : la suppression est impossible.",
    );
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });
});

describe("ConfirmDialog — confirmation par saisie", () => {
  it("n'active la confirmation qu'avec le texte exact et réinitialise à la réouverture", async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn();
    render(
      <ControlledConfirmDialog
        title="Enregistrer le paiement"
        description="Le paiement de 120 USD sera validé et un reçu généré."
        confirmLabel="Valider le paiement"
        confirmationText="PAYER"
        onConfirm={onConfirm}
      />,
    );

    const input = await screen.findByLabelText(
      "Saisissez « PAYER » pour confirmer",
    );
    const confirm = screen.getByRole("button", {
      name: "Valider le paiement",
    });
    expect(confirm).toBeDisabled();

    await user.type(input, "payer");
    expect(confirm).toBeDisabled();

    await user.clear(input);
    await user.type(input, "PAYER");
    expect(confirm).toBeEnabled();

    await user.click(screen.getByRole("button", { name: "Annuler" }));
    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    });

    await user.click(screen.getByRole("button", { name: "Rouvrir" }));
    const reopenedInput = await screen.findByLabelText(
      "Saisissez « PAYER » pour confirmer",
    );
    expect(reopenedInput).toHaveValue("");
    expect(
      screen.getByRole("button", { name: "Valider le paiement" }),
    ).toBeDisabled();
  });

  it("accepte un libellé de confirmation personnalisé", async () => {
    const user = userEvent.setup();
    render(
      <ControlledConfirmDialog
        title="Archiver l'élève"
        description="L'élève sera archivé."
        confirmLabel="Archiver"
        confirmationText="MUKENDI KABEYA Jean"
        confirmationLabel="Saisissez le nom complet de l'élève"
        onConfirm={vi.fn()}
      />,
    );

    const input = await screen.findByLabelText(
      "Saisissez le nom complet de l'élève",
    );
    await user.type(input, "MUKENDI KABEYA Jean");
    expect(screen.getByRole("button", { name: "Archiver" })).toBeEnabled();
  });
});
