import * as React from "react";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@/components/ui/dialog";

function DialogHarness({
  size = "md",
  hideCloseButton = false,
}: {
  size?: "sm" | "md" | "lg";
  hideCloseButton?: boolean;
}) {
  const [open, setOpen] = React.useState(false);
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button>Ouvrir le dialogue</Button>
      </DialogTrigger>
      <DialogContent size={size} hideCloseButton={hideCloseButton}>
        <DialogHeader>
          <DialogTitle>Publier les bulletins</DialogTitle>
          <DialogDescription>
            26 bulletins seront publiés pour la période sélectionnée.
          </DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <DialogClose asChild>
            <Button variant="secondary">Annuler</Button>
          </DialogClose>
          <Button>Publier</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

describe("Dialog — primitive accessible", () => {
  it("s'ouvre avec titre et description associés, puis se ferme par le bouton Fermer", async () => {
    const user = userEvent.setup();
    render(<DialogHarness />);

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Ouvrir le dialogue" }),
    );

    const dialog = await screen.findByRole("dialog", {
      name: "Publier les bulletins",
    });
    expect(dialog).toHaveAccessibleDescription(
      "26 bulletins seront publiés pour la période sélectionnée.",
    );
    expect(dialog).toHaveClass("md:max-w-dialog-md", "bg-eleve", "shadow-dialogue");

    await user.click(screen.getByRole("button", { name: "Fermer" }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });

  it("se ferme avec Échap et applique la taille demandée", async () => {
    const user = userEvent.setup();
    render(<DialogHarness size="lg" />);

    await user.click(
      screen.getByRole("button", { name: "Ouvrir le dialogue" }),
    );
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveClass("md:max-w-dialog-lg");

    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });

  it("masque le bouton de fermeture quand hideCloseButton est actif", async () => {
    const user = userEvent.setup();
    render(<DialogHarness size="sm" hideCloseButton />);

    await user.click(
      screen.getByRole("button", { name: "Ouvrir le dialogue" }),
    );
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveClass("md:max-w-dialog-sm");
    expect(
      screen.queryByRole("button", { name: "Fermer" }),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Annuler" }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });
});
