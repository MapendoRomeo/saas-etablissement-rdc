import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { FormField } from "@/components/patterns/form-field";
import { Input } from "@/components/ui/input";

describe("FormField", () => {
  it("lie le label au champ et l'aide par aria-describedby", () => {
    render(
      <FormField id="nom" label="Nom de l'élève" help="Nom, post-nom, prénom">
        <Input />
      </FormField>,
    );

    const input = screen.getByLabelText("Nom de l'élève");
    expect(input).toHaveAttribute("id", "nom");
    expect(input).toHaveAttribute("aria-describedby", "nom-help");
    expect(input).not.toHaveAttribute("aria-invalid");
    expect(screen.getByText("Nom, post-nom, prénom")).toHaveAttribute(
      "id",
      "nom-help",
    );
  });

  it("affiche l'erreur avec role alert, aria-invalid et masque l'aide", () => {
    render(
      <FormField
        id="nom"
        label="Nom de l'élève"
        help="Aide"
        error="Indiquez le nom de l'élève."
      >
        <Input />
      </FormField>,
    );

    const input = screen.getByLabelText("Nom de l'élève");
    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("Indiquez le nom de l'élève.");
    expect(alert).toHaveAttribute("id", "nom-error");
    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(input).toHaveAttribute("aria-describedby", "nom-error");
    expect(screen.queryByText("Aide")).not.toBeInTheDocument();
  });

  it("annonce l'obligatoire aux lecteurs d'écran, sans astérisque visible", () => {
    render(
      <FormField id="nom" label="Nom de l'élève" required>
        <Input />
      </FormField>,
    );

    expect(screen.getByLabelText("Nom de l'élève")).toHaveAttribute(
      "aria-required",
      "true",
    );
  });

  it("signale un champ facultatif dans son libellé", () => {
    render(
      <FormField id="postnom" label="Post-nom" optional>
        <Input />
      </FormField>,
    );

    expect(
      screen.getByLabelText("Post-nom (facultatif)"),
    ).not.toHaveAttribute("aria-required");
  });

  it("affiche le compteur de longueur", () => {
    render(
      <FormField id="description" label="Description" counter="12/255">
        <Input />
      </FormField>,
    );

    expect(screen.getByText("12/255")).toBeInTheDocument();
  });

  it("supporte les enfants fonction recevant les attributs du champ", () => {
    render(
      <FormField id="nom" label="Nom de l'élève" error="Champ obligatoire">
        {(controlProps) => <input {...controlProps} />}
      </FormField>,
    );

    const input = screen.getByLabelText("Nom de l'élève");
    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(input).toHaveAttribute("aria-describedby", "nom-error");
  });
});
