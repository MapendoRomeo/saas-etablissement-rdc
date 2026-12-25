import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useFieldArray } from "react-hook-form";
import { afterEach, describe, expect, it, vi } from "vitest";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampCase,
  ChampInterrupteur,
  ChampSegmente,
  ChampTexte,
  Formulaire,
  choixRequis,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { ErreurApi } from "@/lib/api/requetes";

const DEVISES = [
  { valeur: "USD", libelle: "USD" },
  { valeur: "CDF", libelle: "CDF" },
];

const schema = z.object({
  confirme: z.boolean().refine((v) => v, "Confirmez la remise."),
  currency: choixRequis("Choisissez une devise."),
  libelle: texteRequis("Indiquez un libellé."),
  actif: z.boolean(),
});
type Saisie = z.output<typeof schema>;

function Essai({ surEnvoi }: { surEnvoi: (valeurs: Saisie) => unknown }) {
  const formulaire = useFormulaire({
    schema,
    valeurs: { libelle: "", currency: "", confirme: false, actif: false },
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={surEnvoi}>
      <ChampTexte nom="libelle" libelle="Libellé" />
      <ChampSegmente nom="currency" libelle="Devise" segments={DEVISES} />
      <ChampCase nom="confirme" libelle="Argent remis" />
      <ChampInterrupteur
        nom="actif"
        libelle="Relance"
        aide="Un message part chaque lundi."
      />
      <ActionsFormulaire libelle="Enregistrer" />
    </Formulaire>
  );
}

const schemaEcheances = z.object({
  lignes: z.array(z.object({ date: texteRequis("Indiquez une date.") })),
});

function Echeances() {
  const formulaire = useFormulaire({
    schema: schemaEcheances,
    valeurs: { lignes: [{ date: "" }] },
  });
  const { fields, append } = useFieldArray({
    control: formulaire.control,
    name: "lignes",
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={vi.fn()}>
      {fields.map((ligne, rang) => (
        <ChampTexte
          key={ligne.id}
          nom={`lignes.${rang}.date`}
          libelle={`Échéance ${rang + 1}`}
        />
      ))}
      <button type="button" onClick={() => append({ date: "" })}>
        Ajouter
      </button>
    </Formulaire>
  );
}

const bouton = () => screen.getByRole("button", { name: "Enregistrer" });
const envoyer = () => userEvent.click(bouton());

afterEach(() => {
  vi.restoreAllMocks();
});

describe("Formulaire", () => {
  it("mène au résumé dès le premier envoi refusé, une fois affiché", async () => {
    // jsdom accepte de focaliser un élément masqué, pas un navigateur : on
    // retient donc ce que chaque élément contenait en recevant le focus.
    const recus: string[] = [];
    const origine = HTMLElement.prototype.focus;
    vi.spyOn(HTMLElement.prototype, "focus").mockImplementation(function (
      this: HTMLElement,
      options?: FocusOptions,
    ) {
      recus.push(this.textContent ?? "");
      origine.call(this, options);
    });
    const user = userEvent.setup();
    render(<Essai surEnvoi={vi.fn()} />);
    await user.click(screen.getByLabelText("Libellé"));
    recus.length = 0;
    await user.keyboard("{Enter}");

    const resume = screen.getByText("3 champs sont à corriger.");
    await waitFor(() => expect(recus).toHaveLength(1));
    expect(recus[0]).toContain("3 champs sont à corriger.");
    expect(document.activeElement).toContainElement(resume);

    // La correction qui suit n'est pas interrompue par un nouveau focus.
    await user.type(screen.getByLabelText("Libellé"), "A{Backspace}B");
    expect(screen.getByLabelText("Libellé")).toHaveFocus();
    expect(screen.getByLabelText("Libellé")).toHaveValue("B");
  });

  it("efface l'erreur d'un champ dès qu'il est corrigé, sans le quitter", async () => {
    const user = userEvent.setup();
    render(<Essai surEnvoi={vi.fn()} />);
    const libelle = screen.getByLabelText("Libellé");
    await user.click(libelle);
    await user.tab();
    expect(await screen.findByText("Indiquez un libellé.")).toBeInTheDocument();
    await user.type(libelle, "A");
    await waitFor(() =>
      expect(screen.queryByText("Indiquez un libellé.")).not.toBeInTheDocument(),
    );
    expect(libelle).toHaveFocus();
  });

  it("ne reproche rien aux lignes d'une liste quand on en ajoute une", async () => {
    const user = userEvent.setup();
    render(<Echeances />);
    await user.click(screen.getByRole("button", { name: "Ajouter" }));
    expect(await screen.findByLabelText("Échéance 2")).toBeInTheDocument();
    // La validation est asynchrone : on lui laisse le temps de se tromper.
    await new Promise((suite) => setTimeout(suite, 50));
    expect(screen.queryByText("Indiquez une date.")).not.toBeInTheDocument();
  });

  it("n'affiche rien entre l'appui et le relâchement du bouton d'envoi", async () => {
    const user = userEvent.setup();
    render(<Essai surEnvoi={vi.fn()} />);
    const libelle = screen.getByLabelText("Libellé");
    await user.click(libelle);
    await user.pointer({ keys: "[MouseLeft>]", target: bouton() });
    // Un message à cet instant déplacerait le bouton : le clic serait perdu.
    expect(libelle).toHaveFocus();
    expect(screen.queryByText("Indiquez un libellé.")).not.toBeInTheDocument();
    await user.pointer({ keys: "[/MouseLeft]", target: bouton() });
    expect(await screen.findByText("Indiquez un libellé.")).toBeInTheDocument();
  });

  it("montre l'envoi en cours et n'envoie qu'une fois", async () => {
    let terminer = () => {};
    const surEnvoi = vi.fn(
      () => new Promise<void>((resoudre) => (terminer = resoudre)),
    );
    const user = userEvent.setup();
    render(<Essai surEnvoi={surEnvoi} />);
    await user.type(screen.getByLabelText("Libellé"), "Avance");
    await user.click(screen.getByRole("radio", { name: "USD" }));
    await user.click(screen.getByText("Argent remis"));
    await user.click(bouton());
    const enCours = await screen.findByRole("button", {
      name: "Enregistrement…",
    });
    expect(enCours).toBeDisabled();
    await user.click(enCours);
    terminer();
    await waitFor(() => expect(bouton()).toBeEnabled());
    expect(surEnvoi).toHaveBeenCalledTimes(1);
  });

  it("relie chaque champ à son erreur et y ramène depuis le résumé", async () => {
    const surEnvoi = vi.fn();
    render(<Essai surEnvoi={surEnvoi} />);
    await envoyer();

    const devise = screen.getByRole("radiogroup", { name: "Devise" });
    expect(devise).toBeInvalid();
    expect(devise).toBeRequired();
    expect(devise).toHaveAccessibleDescription("Choisissez une devise.");
    const remise = screen.getByRole("checkbox", { name: "Argent remis" });
    expect(remise).toBeInvalid();
    expect(remise).toHaveAccessibleDescription("Confirmez la remise.");

    // Le résumé suit l'ordre de l'écran, pas celui du schéma.
    expect(
      screen.getAllByRole("link").map((lien) => lien.textContent),
    ).toEqual([
      "Libellé : Indiquez un libellé.",
      "Devise : Choisissez une devise.",
      "Argent remis : Confirmez la remise.",
    ]);
    // Un groupe ne prend pas le focus : le lien mène à son premier choix.
    await userEvent.click(screen.getByRole("link", { name: /^Devise/ }));
    expect(screen.getByRole("radio", { name: "USD" })).toHaveFocus();
    await userEvent.click(screen.getByRole("link", { name: /^Argent remis/ }));
    expect(remise).toHaveFocus();
    expect(surEnvoi).not.toHaveBeenCalled();
  });

  it("transmet booléens et choix, et garde l'aide d'un interrupteur", async () => {
    const surEnvoi = vi.fn();
    render(<Essai surEnvoi={surEnvoi} />);
    await userEvent.type(screen.getByLabelText("Libellé"), "Avance");
    await userEvent.click(screen.getByRole("radio", { name: "CDF" }));
    await userEvent.click(screen.getByText("Argent remis"));
    const relance = screen.getByRole("switch", { name: "Relance" });
    expect(relance).toHaveAccessibleDescription("Un message part chaque lundi.");
    await userEvent.click(relance);
    await envoyer();
    await waitFor(() =>
      expect(surEnvoi).toHaveBeenCalledWith({
        libelle: "Avance",
        currency: "CDF",
        confirme: true,
        actif: true,
      }),
    );
  });

  it("n'attend pas de choix tant que le focus reste dans le groupe", async () => {
    render(<Essai surEnvoi={vi.fn()} />);
    await userEvent.click(screen.getByLabelText("Libellé"));
    await userEvent.tab();
    const usd = screen.getByRole("radio", { name: "USD" });
    expect(usd).toHaveFocus();
    expect(screen.queryByText("Choisissez une devise.")).not.toBeInTheDocument();
    await userEvent.tab();
    expect(
      await screen.findByText("Choisissez une devise."),
    ).toBeInTheDocument();
  });

  it("place un refus de l'API sous son champ, le reste en tête", async () => {
    render(
      <Essai
        surEnvoi={() =>
          Promise.reject(
            new ErreurApi({
              statut: 422,
              code: "VALIDATION_ERROR",
              message: "Les informations saisies sont invalides.",
              details: ["currency : La caisse est en USD.", "Période close."],
              requestId: "req_1",
            }),
          )
        }
      />,
    );
    await userEvent.type(screen.getByLabelText("Libellé"), "Avance");
    await userEvent.click(screen.getByRole("radio", { name: "CDF" }));
    await userEvent.click(screen.getByText("Argent remis"));
    await envoyer();
    expect(
      await screen.findByText("Les informations saisies sont invalides."),
    ).toBeInTheDocument();
    expect(screen.getByText("Période close.")).toBeInTheDocument();
    expect(screen.queryByText("req_1")).not.toBeInTheDocument();
    expect(
      screen.getByRole("radiogroup", { name: "Devise" }),
    ).toHaveAccessibleDescription("La caisse est en USD.");
    expect(screen.getByLabelText("Libellé")).toHaveValue("Avance");
  });

  it("donne la référence à transmettre au support sur une panne du serveur", async () => {
    render(
      <Essai
        surEnvoi={() =>
          Promise.reject(
            new ErreurApi({
              statut: 500,
              code: "INTERNAL_ERROR",
              message: "Le service a rencontré une erreur.",
              details: [],
              requestId: "req_2",
            }),
          )
        }
      />,
    );
    await userEvent.type(screen.getByLabelText("Libellé"), "Avance");
    await userEvent.click(screen.getByRole("radio", { name: "CDF" }));
    await userEvent.click(screen.getByText("Argent remis"));
    await envoyer();
    expect(await screen.findByText("req_2")).toBeInTheDocument();
  });
});
