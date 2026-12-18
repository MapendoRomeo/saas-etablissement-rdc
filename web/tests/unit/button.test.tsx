import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Button } from "@/components/ui/button";

describe("Button", () => {
  it("rend un bouton de type button par défaut et appelle onClick", async () => {
    const user = userEvent.setup();
    const onClick = vi.fn();
    render(<Button onClick={onClick}>Enregistrer</Button>);

    const button = screen.getByRole("button", { name: "Enregistrer" });
    expect(button).toHaveAttribute("type", "button");
    expect(button).toHaveClass("bg-brand-700");

    await user.click(button);
    expect(onClick).toHaveBeenCalledTimes(1);
  });

  it("applique les variantes et tailles", () => {
    render(
      <>
        <Button variant="secondary" size="sm">
          Annuler
        </Button>
        <Button variant="destructive" size="lg">
          Supprimer
        </Button>
        <Button variant="ghost">Retour</Button>
        <Button variant="link">Voir</Button>
      </>,
    );

    expect(screen.getByRole("button", { name: "Annuler" })).toHaveClass(
      "border-neutral-200",
      "h-8",
    );
    expect(screen.getByRole("button", { name: "Supprimer" })).toHaveClass(
      "bg-danger-600",
      "h-12",
    );
    expect(screen.getByRole("button", { name: "Retour" })).toHaveClass(
      "text-brand-700",
    );
    expect(screen.getByRole("button", { name: "Voir" })).toHaveClass(
      "underline-offset-4",
    );
  });

  it("est désactivé quand disabled est passé", async () => {
    const user = userEvent.setup();
    const onClick = vi.fn();
    render(
      <Button disabled onClick={onClick}>
        Enregistrer
      </Button>,
    );

    const button = screen.getByRole("button", { name: "Enregistrer" });
    expect(button).toBeDisabled();
    await user.click(button);
    expect(onClick).not.toHaveBeenCalled();
  });

  it("en chargement : libellé de chargement, désactivé et aria-busy", async () => {
    const user = userEvent.setup();
    const onClick = vi.fn();
    render(
      <Button loading onClick={onClick}>
        Enregistrer
      </Button>,
    );

    const button = screen.getByRole("button", { name: "Enregistrement…" });
    expect(button).toBeDisabled();
    expect(button).toHaveAttribute("aria-busy", "true");
    await user.click(button);
    expect(onClick).not.toHaveBeenCalled();
  });

  it("accepte un libellé de chargement personnalisé", () => {
    render(
      <Button loading loadingText="Connexion…">
        Se connecter
      </Button>,
    );

    expect(screen.getByRole("button", { name: "Connexion…" })).toBeDisabled();
  });

  it("rend un lien avec les styles du bouton quand asChild est vrai", () => {
    render(
      <Button asChild>
        <a href="/connexion">Se connecter</a>
      </Button>,
    );

    const link = screen.getByRole("link", { name: "Se connecter" });
    expect(link).toHaveClass("bg-brand-700");
  });
});
