import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { DataTable, type DataTableColumnDef } from "@/components/patterns/data-table";
import { Button } from "@/components/ui/button";

type Student = {
  id: string;
  name: string;
  status: string;
  amount: number;
};

const students: Student[] = [
  { id: "1", name: "MUKENDI KABEYA Jean", status: "Présent", amount: 120 },
  { id: "2", name: "ILUNGA MUTEBA Alice", status: "Absent", amount: 80 },
  { id: "3", name: "KABONGO MWAMBA Paul", status: "Présent", amount: 150 },
  { id: "4", name: "TSHIBANGU KALALA Marie", status: "Retard", amount: 90 },
];

const columns: DataTableColumnDef<Student>[] = [
  { accessorKey: "name", header: "Élève" },
  { accessorKey: "status", header: "Statut" },
  {
    accessorKey: "amount",
    header: "Montant",
    cell: ({ getValue }) => (
      <span className="tabular">{getValue<number>()}</span>
    ),
  },
];

const statusFilter = {
  id: "status",
  label: "Statut",
  options: [
    { label: "Présent", value: "Présent" },
    { label: "Absent", value: "Absent" },
    { label: "Retard", value: "Retard" },
  ],
};

function getBodyRows() {
  return screen.getAllByRole("row").slice(1);
}

function getBodyCells() {
  return getBodyRows().map((row) => within(row).getAllByRole("cell"));
}

function getBodyRowNames() {
  return getBodyCells().map((cells) => cells[0].textContent);
}

function getBodyRowAmounts() {
  return getBodyCells().map((cells) => cells[2].textContent);
}

beforeEach(() => {
  sessionStorage.clear();
});

describe("DataTable — structure et lecture", () => {
  it("expose caption, en-têtes de colonne et résumé accordé", () => {
    render(
      <DataTable
        columns={columns}
        data={students}
        caption="Liste des élèves"
        entityLabel="élève"
      />,
    );

    expect(
      screen.getByRole("table", { name: "Liste des élèves" }),
    ).toBeInTheDocument();
    const header = screen.getByRole("columnheader", { name: "Élève" });
    expect(header).toHaveAttribute("scope", "col");
    expect(getBodyRows()).toHaveLength(4);
    expect(screen.getByText("4 élèves")).toBeInTheDocument();
    expect(getBodyCells()[0][2].firstElementChild).toHaveClass("tabular");
  });

  it("affiche l'état vide avec un message par défaut ou personnalisé", () => {
    const { rerender } = render(
      <DataTable columns={columns} data={[]} caption="Élèves" />,
    );

    expect(screen.getByText("Aucun élément à afficher.")).toBeInTheDocument();
    expect(screen.getByText("0 élément")).toBeInTheDocument();

    rerender(
      <DataTable
        columns={columns}
        data={[]}
        caption="Élèves"
        emptyMessage="Aucun élève inscrit cette année."
      />,
    );

    expect(
      screen.getByText("Aucun élève inscrit cette année."),
    ).toBeInTheDocument();
  });

  it("affiche les actions de ligne dans une colonne dédiée", () => {
    render(
      <DataTable
        columns={columns}
        data={students}
        caption="Élèves"
        rowActions={(row) => (
          <button type="button" aria-label={`Actions pour ${row.name}`}>
            ⋮
          </button>
        )}
      />,
    );

    expect(
      screen.getByRole("columnheader", { name: "Actions" }),
    ).toBeInTheDocument();
    expect(
      screen.getAllByRole("button", { name: /Actions pour/ }),
    ).toHaveLength(4);
  });
});

describe("DataTable — tri", () => {
  it("trie les colonnes de texte et numériques avec aria-sort", async () => {
    const user = userEvent.setup();
    render(<DataTable columns={columns} data={students} caption="Élèves" />);

    const nameHeader = screen.getByRole("columnheader", { name: "Élève" });
    await user.click(screen.getByRole("button", { name: "Élève" }));
    expect(nameHeader).toHaveAttribute("aria-sort", "ascending");
    expect(getBodyRowNames()).toEqual([
      "ILUNGA MUTEBA Alice",
      "KABONGO MWAMBA Paul",
      "MUKENDI KABEYA Jean",
      "TSHIBANGU KALALA Marie",
    ]);

    const amountHeader = screen.getByRole("columnheader", { name: "Montant" });
    await user.click(screen.getByRole("button", { name: "Montant" }));
    expect(amountHeader).toHaveAttribute("aria-sort", "descending");
    expect(getBodyRowAmounts()).toEqual(["150", "120", "90", "80"]);

    await user.click(screen.getByRole("button", { name: "Montant" }));
    expect(amountHeader).toHaveAttribute("aria-sort", "ascending");
    expect(getBodyRowAmounts()).toEqual(["80", "90", "120", "150"]);

    await user.click(screen.getByRole("button", { name: "Montant" }));
    expect(amountHeader).not.toHaveAttribute("aria-sort");
    expect(getBodyRowAmounts()).toEqual(["120", "80", "150", "90"]);
  });
});

describe("DataTable — recherche et filtres", () => {
  it("filtre par recherche et par colonne puis réinitialise", async () => {
    const user = userEvent.setup();
    render(
      <DataTable
        columns={columns}
        data={students}
        caption="Élèves"
        entityLabel="élève"
        filters={[statusFilter]}
      />,
    );

    const search = screen.getByRole("searchbox", {
      name: "Rechercher dans le tableau",
    });
    await user.type(search, "kabongo");
    expect(getBodyRowNames()).toEqual(["KABONGO MWAMBA Paul"]);
    expect(screen.getByText("1 élève")).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Réinitialiser les filtres" }),
    );
    expect(search).toHaveValue("");
    expect(getBodyRows()).toHaveLength(4);
    expect(
      screen.queryByRole("button", { name: "Réinitialiser les filtres" }),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("combobox", { name: "Statut" }));
    await user.click(await screen.findByRole("option", { name: "Absent" }));

    expect(getBodyRowNames()).toEqual(["ILUNGA MUTEBA Alice"]);
    expect(screen.getByText("1 élève")).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Réinitialiser les filtres" }),
    );
    expect(getBodyRows()).toHaveLength(4);
    expect(screen.getByRole("combobox", { name: "Statut" })).toHaveTextContent(
      "Tous",
    );
  });

  it("restaure recherche et filtres d'une session à l'autre avec persistKey", async () => {
    const user = userEvent.setup();
    const first = render(
      <DataTable
        columns={columns}
        data={students}
        caption="Élèves"
        persistKey="eleves-session"
      />,
    );

    await user.type(
      screen.getByRole("searchbox", {
        name: "Rechercher dans le tableau",
      }),
      "kabongo",
    );
    expect(getBodyRowNames()).toEqual(["KABONGO MWAMBA Paul"]);
    first.unmount();

    render(
      <DataTable
        columns={columns}
        data={students}
        caption="Élèves"
        persistKey="eleves-session"
      />,
    );

    expect(
      screen.getByRole("searchbox", {
        name: "Rechercher dans le tableau",
      }),
    ).toHaveValue("kabongo");
    expect(getBodyRowNames()).toEqual(["KABONGO MWAMBA Paul"]);
  });
});

describe("DataTable — pagination", () => {
  it("pagine, navigue entre les pages et revient à la première page après filtrage", async () => {
    const user = userEvent.setup();
    render(
      <DataTable
        columns={columns}
        data={students}
        caption="Élèves"
        entityLabel="élève"
        pageSize={2}
      />,
    );

    expect(getBodyRowNames()).toEqual([
      "MUKENDI KABEYA Jean",
      "ILUNGA MUTEBA Alice",
    ]);
    expect(screen.getByText("4 élèves · 2 affichés")).toBeInTheDocument();
    expect(screen.getByText("Page 1 sur 2")).toBeInTheDocument();

    const previous = screen.getByRole("button", { name: "Précédent" });
    const next = screen.getByRole("button", { name: "Suivant" });
    expect(previous).toBeDisabled();
    expect(next).toBeEnabled();

    await user.click(next);
    expect(getBodyRowNames()).toEqual([
      "KABONGO MWAMBA Paul",
      "TSHIBANGU KALALA Marie",
    ]);
    expect(screen.getByText("Page 2 sur 2")).toBeInTheDocument();
    expect(next).toBeDisabled();
    expect(previous).toBeEnabled();

    await user.type(
      screen.getByRole("searchbox", {
        name: "Rechercher dans le tableau",
      }),
      "mukendi",
    );
    expect(getBodyRowNames()).toEqual(["MUKENDI KABEYA Jean"]);
    expect(screen.queryByText(/Page \d+ sur/)).not.toBeInTheDocument();
  });

  it("revient à la première page lors d'un tri", async () => {
    const user = userEvent.setup();
    render(
      <DataTable
        columns={columns}
        data={students}
        caption="Élèves"
        pageSize={2}
      />,
    );

    await user.click(screen.getByRole("button", { name: "Suivant" }));
    expect(screen.getByText("Page 2 sur 2")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Élève" }));
    expect(screen.getByText("Page 1 sur 2")).toBeInTheDocument();
    expect(getBodyRowNames()).toEqual([
      "ILUNGA MUTEBA Alice",
      "KABONGO MWAMBA Paul",
    ]);
  });

  it("revient à une page valide lorsque les données diminuent", async () => {
    const user = userEvent.setup();
    const { rerender } = render(
      <DataTable
        columns={columns}
        data={students}
        caption="Élèves"
        pageSize={2}
      />,
    );

    await user.click(screen.getByRole("button", { name: "Suivant" }));
    expect(screen.getByText("Page 2 sur 2")).toBeInTheDocument();

    rerender(
      <DataTable
        columns={columns}
        data={students.slice(0, 2)}
        caption="Élèves"
        pageSize={2}
      />,
    );

    expect(getBodyRowNames()).toEqual([
      "MUKENDI KABEYA Jean",
      "ILUNGA MUTEBA Alice",
    ]);
    expect(screen.queryByText(/Page \d+ sur/)).not.toBeInTheDocument();
  });
});

describe("DataTable — sélection multiple", () => {
  it("compte les lignes sélectionnées, gère l'état indéterminé et les actions groupées", async () => {
    const user = userEvent.setup();
    const onSelectionChange = vi.fn();
    render(
      <DataTable
        columns={columns}
        data={students}
        caption="Élèves"
        enableSelection
        getRowId={(row) => row.id}
        getRowLabel={(row) => row.name}
        onSelectionChange={onSelectionChange}
        bulkActions={(selectedRows, clearSelection) => (
          <Button type="button" onClick={clearSelection}>
            Archiver ({selectedRows.length})
          </Button>
        )}
      />,
    );

    const headerCheckbox = screen.getByRole("checkbox", {
      name: "Sélectionner toutes les lignes de la page",
    });
    expect(headerCheckbox).toHaveAttribute("aria-checked", "false");

    const firstRowCheckbox = screen.getByRole("checkbox", {
      name: "Sélectionner MUKENDI KABEYA Jean",
    });
    await user.click(firstRowCheckbox);
    expect(screen.getByText("Sélection : 1")).toBeInTheDocument();
    expect(onSelectionChange).toHaveBeenLastCalledWith(["1"]);
    expect(firstRowCheckbox.closest("tr")).toHaveAttribute(
      "data-state",
      "selected",
    );

    await user.click(
      screen.getByRole("checkbox", {
        name: "Sélectionner ILUNGA MUTEBA Alice",
      }),
    );
    expect(headerCheckbox).toHaveAttribute("aria-checked", "mixed");
    expect(screen.getByText("Sélection : 2")).toBeInTheDocument();

    await user.click(headerCheckbox);
    expect(headerCheckbox).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText("Sélection : 4")).toBeInTheDocument();
    expect(onSelectionChange).toHaveBeenLastCalledWith(["1", "2", "3", "4"]);

    await user.click(screen.getByRole("button", { name: "Archiver (4)" }));
    expect(screen.queryByText(/Sélection :/)).not.toBeInTheDocument();
    expect(headerCheckbox).toHaveAttribute("aria-checked", "false");
    expect(onSelectionChange).toHaveBeenLastCalledWith([]);
  });
});

describe("DataTable — lecture seule, densité et vue cartes", () => {
  it("masque sélection et actions de ligne en lecture seule mais conserve consultation et tri", async () => {
    const user = userEvent.setup();
    render(
      <DataTable
        columns={columns}
        data={students}
        caption="Historique"
        readOnly
        enableSelection
        rowActions={(row) => (
          <button type="button" aria-label={`Actions pour ${row.name}`}>
            ⋮
          </button>
        )}
      />,
    );

    expect(screen.queryAllByRole("checkbox")).toHaveLength(0);
    expect(
      screen.queryByRole("button", { name: /Actions pour/ }),
    ).not.toBeInTheDocument();
    expect(screen.getByText("Lecture seule")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Montant" }));
    expect(getBodyRowAmounts()).toEqual(["150", "120", "90", "80"]);
  });

  it("bascule la densité entre confortable et compacte", async () => {
    const user = userEvent.setup();
    render(<DataTable columns={columns} data={students} caption="Élèves" />);

    const table = screen.getByRole("table");
    expect(table).toHaveAttribute("data-density", "comfortable");

    await user.click(
      screen.getByRole("button", { name: "Densité : confortable" }),
    );
    expect(table).toHaveAttribute("data-density", "compact");
    expect(
      screen.getByRole("button", { name: "Densité : compacte" }),
    ).toBeInTheDocument();
  });

  it("rend les lignes en cartes sous le point de rupture md quand renderMobileCard est fourni", () => {
    render(
      <DataTable
        columns={columns}
        data={students}
        caption="Élèves"
        renderMobileCard={(row) => <p>{row.name}</p>}
      />,
    );

    const cards = document.querySelector("[data-slot='data-table-cards']");
    expect(cards).not.toBeNull();
    expect(cards?.querySelectorAll("article")).toHaveLength(4);
    expect(cards).toHaveTextContent("MUKENDI KABEYA Jean");
  });
});
