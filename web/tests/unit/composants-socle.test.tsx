import * as React from "react";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Archive, Clock } from "lucide-react";
import { afterEach, describe, expect, it, vi } from "vitest";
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

  it("écrit l'effectif aussi lisiblement que le libellé", () => {
    allerA("/eleves/1");
    render(
      <Onglets
        libelle="Dossier"
        onglets={[
          { cle: "identite", libelle: "Identité", contenu: "" },
          { cle: "notes", libelle: "Notes", nombre: 3, contenu: "" },
        ]}
      />,
    );
    // Estompé, il tombait à 3,8 pour 1 sur un onglet fermé ; il en faut 4,5.
    expect(screen.getByText("3").className).not.toContain("opacity");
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

  type Cloture = { id: string; caisse: string; par: string | null; attendu: string };

  /** Une clôture de caisse, avec ou sans fiche à ouvrir. */
  function Clotures({ fiche = false, par = "Ruth Kabeya" as string | null }) {
    return (
      <Tableau<Cloture>
        legende="Clôtures"
        cle={(c) => c.id}
        href={fiche ? (c) => `/clotures/${c.id}` : undefined}
        lignes={[{ id: "1", caisse: "Accueil", par, attendu: "62 USD" }]}
        colonnes={[
          { cle: "caisse", titre: "Caisse", rendu: (c) => c.caisse },
          {
            cle: "par",
            titre: "Par",
            secondaire: true,
            mobile: "masquee",
            rendu: (c) => c.par ?? "—",
          },
          {
            cle: "attendu",
            titre: "Attendu",
            mobile: "precision",
            rendu: (c) => c.attendu,
          },
        ]}
        total={{
          libelle: "Total",
          cellules: { par: "1 personne", attendu: "62 USD" },
        }}
      />
    );
  }
  const auTelephone = () =>
    within(screen.getByRole("list", { name: "Clôtures" })).getAllByRole("listitem");
  /** Cachée entre 768 et 1023 px : le seul cas où une colonne disparaît. */
  const cachees = () =>
    screen
      .getAllByRole("columnheader")
      .filter((titre) => titre.classList.contains("hidden"))
      .map((titre) => titre.textContent);

  it("sans fiche, ne cache rien : le téléphone écrit « Libellé : valeur »", () => {
    render(<Clotures />);
    expect(auTelephone()[0]).toHaveTextContent(
      "AccueilPar : Ruth KabeyaAttendu : 62 USD",
    );
    expect(cachees()).toEqual([]);
  });

  it("avec une fiche, y renvoie ce qu'elle donne et garde le reste", () => {
    render(<Clotures fiche />);
    expect(auTelephone()[0]).toHaveTextContent("AccueilAttendu : 62 USD");
    expect(auTelephone()[0]).not.toHaveTextContent("Ruth Kabeya");
    expect(cachees()).toEqual(["Par"]);
  });

  it("fait du lien d'une ligne un bloc : en ligne, son contour de focus n'est pas peint", () => {
    render(<Clotures fiche />);
    // Celui du tableau, puis celui de la liste du téléphone. `11-clavier` le voit à l'écran.
    const liens = screen.getAllByRole("link", { name: "Accueil" });
    expect(liens).toHaveLength(2);
    for (const lien of liens) expect(lien).toHaveClass("block");
  });

  it("se trie aussi au téléphone, où les en-têtes n'existent plus", async () => {
    const user = userEvent.setup();
    const trier = vi.fn();
    const liste = (tri: { cle: string; sens: "asc" | "desc" } | null) => (
      <Tableau
        legende="Élèves"
        cle={(e: { id: string }) => e.id}
        lignes={[{ id: "1" }]}
        tri={tri}
        surTri={trier}
        colonnes={[
          { cle: "name", titre: "Nom", triable: true, rendu: () => "Ruth" },
          { cle: "class", titre: "Classe", rendu: () => "1re A" },
          { cle: "born", titre: "Naissance", triable: true, rendu: () => "2012" },
        ]}
      />
    );
    const { rerender } = render(liste(null));
    await user.click(screen.getByRole("button", { name: "Trier" }));
    // Les seules colonnes qui se trient, comme au bureau.
    const choix = await screen.findAllByRole("menuitem");
    expect(choix.map((entree) => entree.textContent)).toEqual(["Nom", "Naissance"]);
    await user.click(choix[1]!);
    expect(trier).toHaveBeenCalledExactlyOnceWith("born");

    rerender(liste({ cle: "born", sens: "desc" }));
    expect(
      screen.getByRole("button", { name: "Trié par : Naissance, décroissant" }),
    ).toBeInTheDocument();
  });

  it("n'offre aucun tri quand rien ne se trie", () => {
    render(<Clotures />);
    expect(screen.queryByRole("button", { name: /^Tri/ })).toBeNull();
  });

  it("n'écrit pas une case vide au téléphone", () => {
    render(<Clotures par={null} />);
    expect(auTelephone()[0]).not.toHaveTextContent("Par");
  });

  it("nomme chaque somme d'un total qui en a plusieurs", () => {
    render(<Clotures />);
    const [, total] = auTelephone();
    expect(total).toHaveTextContent("TotalPar : 1 personneAttendu : 62 USD");
    for (const libelle of ["Par :", "Attendu :"]) {
      expect(within(total!).getByText(libelle)).not.toHaveClass("sr-only");
    }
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

describe("Statut", () => {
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
