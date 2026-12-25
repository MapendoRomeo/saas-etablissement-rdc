import * as React from "react";
import {
  act,
  createEvent,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Archive, Clock } from "lucide-react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Etapes } from "@/components/patterns/etapes";
import { Graphique, echelleRonde } from "@/components/patterns/graphique";
import {
  GrilleNotes,
  GrillePresences,
  type LigneNote,
  type LignePresence,
} from "@/components/patterns/grilles";
import { ChampRechercheListe } from "@/components/patterns/liste";
import { MenuActions } from "@/components/patterns/menu-actions";
import { Onglets } from "@/components/patterns/onglets";
import { SelecteurRecherche } from "@/components/patterns/selecteur-recherche";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import {
  Televersement,
  formatTaille,
} from "@/components/patterns/televersement";
import { allerA, routeur } from "../aide/navigation";
import { rendreEcran, simulerApi } from "../aide/ecran";

afterEach(() => {
  vi.unstubAllGlobals();
  routeur.push.mockClear();
});

const espaces = (texte: string | null) => texte?.replace(/[\u00a0\u202f]/g, " ");

describe("GrilleNotes", () => {
  const INITIALES: LigneNote[] = [
    { id: "1", nom: "KABEYA Ruth", valeur: "", absent: false },
    { id: "2", nom: "MUKENDI Jean", valeur: "12", absent: false },
    {
      id: "3",
      nom: "NGOY Aline",
      valeur: "15",
      absent: false,
      verrouillee: true,
    },
    { id: "4", nom: "TSHALA Marc", valeur: "", absent: false },
  ];

  function Essai({ lignes = INITIALES }: { lignes?: LigneNote[] }) {
    const [etat, setEtat] = React.useState(lignes);
    return (
      <GrilleNotes
        legende="Notes d'Algèbre"
        lignes={etat}
        surSaisie={(id, saisie) =>
          setEtat((avant) =>
            avant.map((l) => (l.id === id ? { ...l, ...saisie } : l)),
          )
        }
      />
    );
  }
  const note = (nom: string) =>
    screen.getByRole("textbox", { name: `Note de ${nom} sur 20` });

  it("se parcourt avec Entrée et Maj+Entrée, en sautant les notes publiées", async () => {
    const user = userEvent.setup();
    render(<Essai />);
    await user.click(note("KABEYA Ruth"));
    await user.keyboard("14,5{Enter}");
    expect(note("MUKENDI Jean")).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(note("TSHALA Marc")).toHaveFocus();
    await user.keyboard("{Shift>}{Enter}{/Shift}");
    expect(note("MUKENDI Jean")).toHaveFocus();
    await user.keyboard("{ArrowUp}");
    expect(note("KABEYA Ruth")).toHaveFocus();
    expect(note("KABEYA Ruth")).toHaveValue("14,5");
    expect(note("NGOY Aline")).toBeDisabled();
  });

  it("signale une note hors barème sans effacer la saisie", async () => {
    const user = userEvent.setup();
    render(<Essai />);
    await user.type(note("KABEYA Ruth"), "25");
    expect(note("KABEYA Ruth")).toHaveValue("25");
    expect(note("KABEYA Ruth")).toHaveAccessibleDescription(
      "La note doit être comprise entre 0 et 20.",
    );
  });

  it("répartit une colonne collée depuis un tableur", () => {
    render(<Essai />);
    const champ = note("KABEYA Ruth");
    const colle = createEvent.paste(champ, {
      clipboardData: { getData: () => "10\tx\r\n11,5\r\n12\r\n" },
    });
    fireEvent(champ, colle);
    expect(note("KABEYA Ruth")).toHaveValue("10");
    expect(note("MUKENDI Jean")).toHaveValue("11,5");
    // La note publiée n'est pas touchée : la valeur suivante la saute.
    expect(note("NGOY Aline")).toHaveValue("15");
    expect(note("TSHALA Marc")).toHaveValue("12");
  });

  it("distingue l'absence d'une note manquante", async () => {
    const user = userEvent.setup();
    render(<Essai />);
    expect(screen.getAllByText("Manquante")).toHaveLength(2);
    await user.click(
      screen.getByRole("checkbox", { name: "KABEYA Ruth absent" }),
    );
    expect(note("KABEYA Ruth")).toBeDisabled();
    expect(screen.getAllByText("Manquante")).toHaveLength(1);
  });
});

describe("GrillePresences", () => {
  function Essai() {
    const [etat, setEtat] = React.useState<LignePresence[]>([
      { id: "1", nom: "KABEYA Ruth", valeur: null },
      { id: "2", nom: "MUKENDI Jean", valeur: null },
    ]);
    return (
      <GrillePresences
        legende="Appel"
        lignes={etat}
        surChoix={(id, valeur) =>
          setEtat((avant) =>
            avant.map((l) => (l.id === id ? { ...l, valeur } : l)),
          )
        }
      />
    );
  }
  const groupe = (nom: string) =>
    screen.getByRole("radiogroup", { name: `Présence de ${nom}` });

  it("ne présélectionne rien", () => {
    render(<Essai />);
    for (const radio of screen.getAllByRole("radio")) {
      expect(radio).not.toBeChecked();
    }
  });

  it("choisit par la lettre et passe à l'élève suivant", async () => {
    const user = userEvent.setup();
    render(<Essai />);
    within(groupe("KABEYA Ruth"))
      .getByRole("radio", { name: "Présent" })
      .focus();
    await user.keyboard("a");
    expect(
      within(groupe("KABEYA Ruth")).getByRole("radio", { name: "Absent" }),
    ).toBeChecked();
    expect(groupe("MUKENDI Jean")).toContainElement(
      document.activeElement as HTMLElement,
    );
    await user.keyboard("r{ArrowUp}");
    expect(
      within(groupe("MUKENDI Jean")).getByRole("radio", { name: "Retard" }),
    ).toBeChecked();
    expect(
      within(groupe("KABEYA Ruth")).getByRole("radio", { name: "Absent" }),
    ).toHaveFocus();
  });
});

describe("SelecteurRecherche", () => {
  type Eleve = { id: string; nom: string; matricule: string };
  const ELEVES: Eleve[] = [
    { id: "1", nom: "Kabéya Ruth", matricule: "ELV-1" },
    { id: "2", nom: "Mukendi Jean", matricule: "ELV-2" },
  ];

  function Essai({ distant = false }: { distant?: boolean }) {
    const [choix, setChoix] = React.useState<Eleve | null>(null);
    const affichage = {
      cleDe: (e: Eleve) => e.id,
      libelleDe: (e: Eleve) => e.nom,
      detailDe: (e: Eleve) => e.matricule,
      valeur: choix,
      surChangement: setChoix,
      "aria-label": "Élève",
    };
    return (
      <>
        {distant ? (
          <SelecteurRecherche<Eleve> chemin="/students" {...affichage} />
        ) : (
          <SelecteurRecherche<Eleve> options={ELEVES} {...affichage} />
        )}
        <output>{choix?.id ?? "aucun"}</output>
      </>
    );
  }

  it("montre toute une longue liste, ou dit qu'elle est coupée", async () => {
    const user = userEvent.setup({ delay: null });
    const liste = (total: number) => (
      <SelecteurRecherche<number>
        options={Array.from({ length: total }, (_, rang) => rang + 1)}
        cleDe={String}
        libelleDe={(rang) => `Action ${rang}`}
        valeur={null}
        surChangement={() => {}}
        aria-label={`Liste de ${total}`}
      />
    );
    const affichees = () => document.querySelectorAll("[role=option]").length;

    const { unmount } = rendreEcran(liste(192));
    await user.click(screen.getByRole("combobox"));
    expect(affichees()).toBe(192);
    expect(screen.queryByText(/précisez votre recherche/)).toBeNull();
    unmount();

    rendreEcran(liste(301));
    await user.click(screen.getByRole("combobox"));
    expect(affichees()).toBe(300);
    expect(
      screen.getByText("300 premiers sur 301 : précisez votre recherche."),
    ).toBeVisible();
    await user.paste("Action 301");
    expect(affichees()).toBe(1);
  });

  it("filtre sans accents et choisit au clavier", async () => {
    const user = userEvent.setup();
    rendreEcran(<Essai />);
    const champ = screen.getByRole("combobox", { name: "Élève" });
    await user.type(champ, "kabeya");
    expect(champ).toHaveAttribute("aria-expanded", "true");
    const options = await screen.findAllByRole("option");
    expect(options).toHaveLength(1);
    expect(champ).toHaveAttribute("aria-activedescendant", options[0]!.id);
    await user.keyboard("{Enter}");
    expect(screen.getByText("1", { selector: "output" })).toBeInTheDocument();
    expect(champ).toHaveValue("Kabéya Ruth");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Effacer le choix" }));
    expect(screen.getByText("aucun")).toBeInTheDocument();
  });

  it("interroge l'API après une pause de frappe", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /students": ({ recherche }) => ({
        corps: {
          items: ELEVES.filter((e) =>
            e.nom.toLowerCase().includes(recherche.get("q") ?? ""),
          ),
        },
      }),
    });
    rendreEcran(<Essai distant />);
    await user.type(screen.getByRole("combobox"), "muk");
    await waitFor(() =>
      expect(screen.getAllByRole("option")).toHaveLength(1),
    );
    await user.click(screen.getByRole("option", { name: /Mukendi Jean/ }));
    expect(screen.getByText("2", { selector: "output" })).toBeInTheDocument();
    // Une lecture à l'ouverture, une après la pause : pas une par lettre.
    expect(appels.mock.calls.length).toBeLessThanOrEqual(2);
  });
});

describe("ChampRechercheListe", () => {
  /** L'URL ne rend la recherche qu'après un délai, comme sur un appareil lent. */
  function Essai({ retard }: { retard: number }) {
    const [valeur, setValeur] = React.useState("");
    const chercher = React.useCallback(
      (q: string) => void setTimeout(() => setValeur(q), retard),
      [retard],
    );
    return (
      <>
        <ChampRechercheListe
          valeur={valeur}
          surChangement={chercher}
          invite="Rechercher un élève"
        />
        <output>{valeur}</output>
        <button type="button" onClick={() => setValeur("")}>
          Effacer
        </button>
      </>
    );
  }

  it("ne perd ni lettre ni espace quand la recherche revient en retard", async () => {
    const user = userEvent.setup();
    render(<Essai retard={250} />);
    const champ = screen.getByRole("searchbox");
    await user.type(champ, "KABEYA ");
    await act(() => new Promise((suite) => setTimeout(suite, 320)));
    await user.type(champ, "Ru");
    await act(() => new Promise((suite) => setTimeout(suite, 310)));
    await user.type(champ, "th");
    expect(champ).toHaveValue("KABEYA Ruth");
    expect(
      await screen.findByText("KABEYA Ruth", { selector: "output" }),
    ).toBeInTheDocument();
    expect(champ).toHaveValue("KABEYA Ruth");
  });

  it("s'aligne quand les filtres sont effacés", async () => {
    const user = userEvent.setup();
    render(<Essai retard={0} />);
    await user.type(screen.getByRole("searchbox"), "Kab");
    await screen.findByText("Kab", { selector: "output" });
    await user.click(screen.getByRole("button", { name: "Effacer" }));
    expect(screen.getByRole("searchbox")).toHaveValue("");
  });
});

describe("Onglets", () => {
  it("retient l'onglet dans l'URL et l'ouvre depuis un lien", async () => {
    const user = userEvent.setup();
    const onglets = [
      { cle: "identite", libelle: "Identité", contenu: "Contenu identité" },
      { cle: "notes", libelle: "Notes", nombre: 3, contenu: "Contenu notes" },
    ];
    allerA("/eleves/1?onglet=notes&page=2&annee=a-1");
    render(<Onglets libelle="Dossier" onglets={onglets} />);
    expect(screen.getByRole("tabpanel")).toHaveTextContent("Contenu notes");

    await user.click(screen.getByRole("tab", { name: "Identité" }));
    expect(screen.getByRole("tabpanel")).toHaveTextContent("Contenu identité");
    expect(window.location.search).toBe("?annee=a-1");
    await user.keyboard("{ArrowRight}");
    expect(window.location.search).toBe("?annee=a-1&onglet=notes");
  });
});

describe("MenuActions", () => {
  it("ignore les actions interdites et place la destructive en dernier", async () => {
    const user = userEvent.setup();
    const archiver = vi.fn();
    render(
      <MenuActions
        libelle="Actions pour KABEYA Ruth"
        actions={[
          { libelle: "Archiver", icone: Archive, destructive: true, surChoix: archiver },
          false,
          { libelle: "Modifier", href: "/eleves/1/modifier" },
        ]}
      />,
    );
    await user.click(
      screen.getByRole("button", { name: "Actions pour KABEYA Ruth" }),
    );
    const entrees = await screen.findAllByRole("menuitem");
    expect(entrees.map((e) => e.textContent)).toEqual(["Modifier", "Archiver"]);
    await user.click(entrees[1]!);
    expect(archiver).toHaveBeenCalledOnce();

    await user.click(screen.getByRole("button"));
    await user.click(await screen.findByRole("menuitem", { name: "Modifier" }));
    expect(routeur.push).toHaveBeenCalledWith("/eleves/1/modifier");
  });

  it("disparaît sans action permise", () => {
    const { container } = render(
      <MenuActions libelle="Actions" actions={[false, null]} />,
    );
    expect(container).toBeEmptyDOMElement();
  });
});

describe("Tableau", () => {
  it("rend un total et des nombres alignés, avec un seul lien par ligne", () => {
    render(
      <Tableau
        legende="Paiements"
        cle={(p: { id: string; nom: string; montant: number }) => p.id}
        href={(p) => `/finances/paiements/${p.id}`}
        lignes={[{ id: "1", nom: "KABEYA", montant: 50 }]}
        colonnes={[
          { cle: "nom", titre: "Élève", rendu: (p) => p.nom },
          {
            cle: "montant",
            titre: "Montant",
            alignement: "droite",
            rendu: (p) => `${p.montant} USD`,
          },
        ]}
        total={{ libelle: "Total de la page", cellules: { montant: "50 USD" } }}
      />,
    );
    const tableau = screen.getByRole("table", { name: "Paiements" });
    expect(within(tableau).getAllByRole("link")).toHaveLength(1);
    expect(
      within(tableau).getByRole("row", { name: "Total de la page 50 USD" }),
    ).toBeInTheDocument();
  });
});

describe("Graphique", () => {
  it("donne les valeurs au clavier et en tableau", async () => {
    const user = userEvent.setup();
    render(
      <Graphique
        titre="91 % de présence en novembre"
        contexte="Année 2026-2027"
        forme="colonnes"
        maximum={100}
        format={(v) => `${v} %`}
        series={[{ cle: "taux", libelle: "Taux" }]}
        points={[
          { libelle: "Oct.", valeurs: { taux: 94 } },
          { libelle: "Nov.", valeurs: { taux: 91 } },
          { libelle: "Déc.", valeurs: { taux: null } },
        ]}
      />,
    );
    expect(
      screen.getByRole("figure", { name: "91 % de présence en novembre" }),
    ).toBeInTheDocument();
    await user.tab();
    await user.keyboard("{ArrowRight}");
    expect(screen.getByText("Nov. : Taux 91 %")).toBeInTheDocument();
    await user.keyboard("{ArrowRight}{ArrowRight}");
    expect(screen.getByText("Déc. : Taux —")).toBeInTheDocument();
    expect(screen.getByText("Voir les données")).toBeInTheDocument();
  });

  it("choisit des échelles rondes", () => {
    expect([0, 7, 23, 230, 1_900].map(echelleRonde)).toEqual([
      1, 10, 25, 250, 2_000,
    ]);
  });
});

describe("Televersement", () => {
  it("refuse un mauvais format ou un fichier trop lourd avant l'envoi", () => {
    const surDepot = vi.fn();
    render(
      <Televersement
        libelle="Choisir un fichier"
        types={["application/pdf"]}
        formats="PDF"
        tailleMax={1_048_576}
        fichiers={[]}
        surDepot={surDepot}
        multiple
      />,
    );
    const champ = screen.getByLabelText("Choisir un fichier", {
      selector: "input",
    });
    const pdf = new File(["x"], "acte.pdf", { type: "application/pdf" });
    const lourd = new File(["x"], "gros.pdf", { type: "application/pdf" });
    Object.defineProperty(lourd, "size", { value: 3 * 1_048_576 });
    const texte = new File(["x"], "notes.txt", { type: "text/plain" });
    fireEvent.change(champ, { target: { files: [pdf, lourd, texte] } });

    expect(surDepot).toHaveBeenCalledWith([pdf]);
    expect(espaces(screen.getByRole("alert").textContent)).toContain(
      "gros.pdf : 3 Mo, au-delà des 1 Mo autorisés.",
    );
    expect(screen.getByRole("alert")).toHaveTextContent(
      "notes.txt : format non accepté (PDF).",
    );
  });

  it("montre la progression réelle et le motif d'un refus", () => {
    render(
      <Televersement
        libelle="Choisir un fichier"
        types={["application/pdf"]}
        formats="PDF"
        tailleMax={1_048_576}
        surDepot={vi.fn()}
        fichiers={[
          { id: "1", nom: "a.pdf", taille: 10, etat: "envoi", progression: 0.42 },
          {
            id: "2",
            nom: "b.pdf",
            taille: 10,
            etat: "refuse",
            motif: "Fichier infecté.",
          },
        ]}
      />,
    );
    expect(
      screen.getByRole("progressbar", { name: "Envoi de a.pdf" }),
    ).toHaveAttribute("aria-valuenow", "42");
    expect(screen.getByText("Fichier infecté.")).toBeInTheDocument();
  });

  it("écrit les tailles en français", () => {
    expect(espaces(formatTaille(1_468_006))).toBe("1,4 Mo");
    expect(espaces(formatTaille(100))).toBe("1 Ko");
  });
});

describe("Etapes et Statut", () => {
  it("annonce l'étape en cours et celles qui sont terminées", () => {
    render(
      <Etapes
        courante="classe"
        etapes={[
          { cle: "eleve", libelle: "Élève" },
          { cle: "classe", libelle: "Classe" },
        ]}
      />,
    );
    const [faite, active] = screen.getAllByRole("listitem");
    expect(faite).toHaveTextContent("Élève (terminée)");
    expect(active).toHaveAttribute("aria-current", "step");
  });

  it("n'ajoute une icône qu'à un statut qui sort de l'ordinaire", () => {
    const { container, rerender } = render(<Statut>Actif</Statut>);
    expect(container.querySelector("svg")).toBeNull();
    rerender(
      <Statut ton="warning" icone={Clock}>
        En retard
      </Statut>,
    );
    expect(container.querySelector("svg")).toHaveAttribute(
      "aria-hidden",
      "true",
    );
  });
});
