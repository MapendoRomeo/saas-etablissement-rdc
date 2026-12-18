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
