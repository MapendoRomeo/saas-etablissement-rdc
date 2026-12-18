import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { DateField } from "@/components/patterns/date-field";
import { GradeField } from "@/components/patterns/grade-field";
import { MoneyField } from "@/components/patterns/money-field";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";

const normalizeSpaces = (value: string | null) =>
  (value ?? "").replace(/[  \s]/g, " ");

describe("Input et Textarea", () => {
  it("expose l'état d'erreur via aria-invalid", () => {
    render(<Input aria-label="Nom" aria-invalid />);
    const input = screen.getByRole("textbox", { name: "Nom" });
    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(input).toHaveClass("aria-invalid:border-danger-600");
  });

  it("propage les attributs désactivé et lecture seule", () => {
    render(
      <>
        <Input aria-label="Nom" disabled />
        <Textarea aria-label="Commentaire" readOnly />
      </>,
    );

    expect(screen.getByRole("textbox", { name: "Nom" })).toBeDisabled();
    expect(screen.getByRole("textbox", { name: "Commentaire" })).toHaveAttribute(
      "readonly",
    );
  });
});

describe("DateField", () => {
  it("rend un champ de date natif avec sa valeur ISO", () => {
    render(
      <DateField
        aria-label="Date de début"
        value="2026-10-17"
        onChange={() => {}}
      />,
    );

    const input = screen.getByLabelText("Date de début");
    expect(input).toHaveAttribute("type", "date");
    expect(input).toHaveValue("2026-10-17");
  });
});

describe("MoneyField", () => {
  it("affiche la devise accolée au champ", () => {
    render(<MoneyField aria-label="Montant" currency="CDF" />);

    const input = screen.getByRole("textbox", { name: "Montant" });
    expect(input).toHaveAttribute("inputmode", "decimal");
    expect(input).toHaveClass("tabular");
    expect(screen.getByText("CDF")).toBeInTheDocument();
  });

  it("affiche l'équivalent fourni par le serveur quand la devise diffère", () => {
    render(
      <MoneyField
        aria-label="Montant"
        currency="CDF"
        equivalent={{ amount: "1200", currency: "USD" }}
      />,
    );

    expect(
      normalizeSpaces(screen.getByText(/Équivalent/).textContent),
    ).toBe("Équivalent : 1 200,00 USD");
  });

  it("notifie les saisies brutes sans altérer le séparateur local", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    render(<MoneyField aria-label="Montant" currency="USD" onChange={onChange} />);

    await user.type(screen.getByRole("textbox", { name: "Montant" }), "1200,50");
    expect(onChange).toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: "Montant" })).toHaveValue(
      "1200,50",
    );
  });
});

describe("GradeField", () => {
  it("valide immédiatement la borne maximale et associe le message", async () => {
    const user = userEvent.setup();
    render(<GradeField id="note" aria-label="Note" max={20} />);

    const input = screen.getByRole("textbox", { name: "Note" });
    await user.type(input, "14,5");
    expect(input).toHaveValue("14,5");
    expect(input).not.toHaveAttribute("aria-invalid");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    await user.clear(input);
    await user.type(input, "25");

    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(input).toHaveAttribute("aria-describedby", "note-error");
    const alert = screen.getByRole("alert");
    expect(alert).toHaveAttribute("id", "note-error");
    expect(alert).toHaveTextContent(
      "La note doit être comprise entre 0 et 20.",
    );
  });

  it("accepte le point comme séparateur décimal", async () => {
    const user = userEvent.setup();
    render(<GradeField id="note" aria-label="Note" />);

    await user.type(screen.getByRole("textbox", { name: "Note" }), "14.5");
    expect(screen.getByRole("textbox", { name: "Note" })).not.toHaveAttribute(
      "aria-invalid",
    );
  });

  it("signale une valeur contrôlée hors barème", () => {
    render(
      <GradeField
        id="note"
        aria-label="Note"
        max={20}
        value="21"
        onChange={() => {}}
      />,
    );

    expect(screen.getByRole("textbox", { name: "Note" })).toHaveAttribute(
      "aria-invalid",
      "true",
    );
    expect(screen.getByRole("alert")).toHaveTextContent(
      "La note doit être comprise entre 0 et 20.",
    );
  });

  it("affiche le barème maximal", () => {
    render(<GradeField id="note" aria-label="Note" max={10} />);
    expect(screen.getByText("/ 10")).toBeInTheDocument();
  });
});
