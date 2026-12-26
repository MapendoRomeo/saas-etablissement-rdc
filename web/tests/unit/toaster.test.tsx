import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { toast, Toaster } from "@/components/ui/sonner";

afterEach(async () => {
  await act(async () => {
    toast.dismiss();
  });
});

describe("Toaster — notifications", () => {
  it("affiche un toast de succès dans une zone annoncée poliment", async () => {
    render(<Toaster />);

    act(() => {
      toast.success("Paiement enregistré.", {
        description: "Reçu n° REC-2026-00871 disponible.",
      });
    });

    const toastNode = await screen.findByText("Paiement enregistré.");
    expect(toastNode).toBeInTheDocument();
    expect(
      screen.getByText("Reçu n° REC-2026-00871 disponible."),
    ).toBeInTheDocument();
    expect(
      document.querySelector("[aria-live='polite']"),
    ).not.toBeNull();
    expect(
      screen.getByRole("button", { name: "Fermer la notification" }),
    ).toBeInTheDocument();
  });

  it("montre où est le focus, autour de la notification et sur ses boutons", async () => {
    render(<Toaster />);

    act(() => {
      toast("Salle archivée.", {
        action: { label: "Annuler", onClick: () => {} },
      });
    });

    // Autour de la capsule : la page, où la sarcelle se voit.
    const notification = (await screen.findByText("Salle archivée.")).closest("li");
    expect(notification).toHaveClass(
      "focus-visible:outline-3!",
      "focus-visible:outline-action!",
    );
    // Dedans : l'encre, où elle ne donnerait que 2,1 pour 1.
    for (const nom of ["Annuler", "Fermer la notification"]) {
      expect(screen.getByRole("button", { name: nom })).toHaveClass(
        "focus-visible:outline-3!",
        "focus-visible:outline-sur-encre!",
      );
    }
  });

  it("permet de fermer manuellement une notification", async () => {
    const user = userEvent.setup();
    render(<Toaster />);

    act(() => {
      toast.error("L'action n'a pas pu aboutir.");
    });

    await screen.findByText("L'action n'a pas pu aboutir.");
    const closeButtons = screen.getAllByRole("button", {
      name: "Fermer la notification",
    });
    await user.click(closeButtons[closeButtons.length - 1]);

    await waitFor(() => {
      expect(
        screen.queryByText("L'action n'a pas pu aboutir."),
      ).not.toBeInTheDocument();
    });
  });
});
