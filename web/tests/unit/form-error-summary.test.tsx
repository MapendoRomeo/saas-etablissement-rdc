import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createRef } from "react";
import { describe, expect, it } from "vitest";
import { FormErrorSummary } from "@/components/patterns/form-error-summary";
import { FormField } from "@/components/patterns/form-field";
import { Input } from "@/components/ui/input";

describe("FormErrorSummary", () => {
  it("ne rend rien sans erreur", () => {
    const { container } = render(<FormErrorSummary errors={[]} />);
    expect(container).toBeEmptyDOMElement();
  });

  it("affiche un résumé focusable avec rôle alert et des liens vers les champs", async () => {
    const user = userEvent.setup();
    const summaryRef = createRef<HTMLDivElement>();

    render(
      <form aria-label="Inscription">
        <FormErrorSummary
          ref={summaryRef}
          errors={[
            { fieldId: "nom", label: "Nom de l'élève", message: "Champ obligatoire." },
            { fieldId: "classe", message: "Sélectionnez une classe." },
          ]}
        />
        <FormField id="nom" label="Nom de l'élève" error="Champ obligatoire.">
          <Input />
        </FormField>
        <FormField id="classe" label="Classe" error="Sélectionnez une classe.">
          <Input />
        </FormField>
      </form>,
    );

    const summary = document.querySelector(
      "[data-slot='form-error-summary']",
    ) as HTMLDivElement;
    expect(summary).toHaveAttribute("role", "alert");
    expect(summary).toHaveAttribute("tabindex", "-1");
    expect(summary).toHaveTextContent("Le formulaire contient des erreurs.");
    expect(
      screen.getByRole("link", { name: "Nom de l'élève : Champ obligatoire." }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Sélectionnez une classe." }),
    ).toBeInTheDocument();

    summaryRef.current?.focus();
    expect(summary).toHaveFocus();

    await user.click(
      screen.getByRole("link", { name: "Nom de l'élève : Champ obligatoire." }),
    );
    expect(screen.getByLabelText("Nom de l'élève")).toHaveFocus();
  });
});
