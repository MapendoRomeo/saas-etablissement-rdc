"use client";

import * as React from "react";
import {
  columnFilteringFeature,
  createFilteredRowModel,
  createPaginatedRowModel,
  createSortedRowModel,
  filterFn_equalsString,
  filterFn_includesString,
  globalFilteringFeature,
  rowPaginationFeature,
  rowSelectionFeature,
  rowSortingFeature,
  sortFn_alphanumeric,
  sortFn_basic,
  sortFn_datetime,
  tableFeatures,
  useTable,
  type ColumnDef,
  type ColumnFiltersState,
  type PaginationState,
  type RowData,
  type RowSelectionState,
  type SortingState,
} from "@tanstack/react-table";
import {
  ArrowDown,
  ArrowUp,
  ChevronLeft,
  ChevronRight,
  ChevronsUpDown,
  Search,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  Table,
  TableBody,
  TableCaption,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { cn } from "@/lib/utils";

/**
 * Tableau de données du design system (guide frontend § B.6, UX § 10.1).
 * Tri par colonne (`aria-sort`), recherche et filtres réinitialisables
 * (persistance de session optionnelle via `persistKey`), pagination, sélection
 * multiple avec compteur et actions groupées, densité, lecture seule et vue
 * cartes sur mobile (`renderMobileCard`).
 */
const dataTableFeatures = tableFeatures({
  columnFilteringFeature,
  rowSortingFeature,
  rowSelectionFeature,
  rowPaginationFeature,
  globalFilteringFeature,
  filteredRowModel: createFilteredRowModel(),
  sortedRowModel: createSortedRowModel(),
  paginatedRowModel: createPaginatedRowModel(),
  filterFns: {
    includesString: filterFn_includesString,
    equalsString: filterFn_equalsString,
  },
  sortFns: {
    alphanumeric: sortFn_alphanumeric,
    basic: sortFn_basic,
    datetime: sortFn_datetime,
  },
});

export type DataTableColumnDef<TData extends RowData> = ColumnDef<
  typeof dataTableFeatures,
  TData
>;

export type DataTableDensity = "comfortable" | "compact";

export type DataTableFilterOption = {
  label: string;
  value: string;
};

export type DataTableFilter = {
  /** Identifiant de colonne (`accessorKey` ou `id`). */
  id: string;
  label: string;
  options: DataTableFilterOption[];
};

export type DataTableProps<TData extends RowData> = {
  columns: DataTableColumnDef<TData>[];
  data: TData[];
  /** Décrit le tableau pour les lecteurs d'écran (`<caption>`). */
  caption: string;
  getRowId?: (row: TData, index: number) => string;
  /** Libellé accessible d'une ligne (ex. « MUKENDI KABEYA Jean »). */
  getRowLabel?: (row: TData) => string;
  emptyMessage?: string;
  /** Libellé singulier des lignes (ex. « élève »), accordé dans le résumé. */
  entityLabel?: string;
  /** Total serveur éventuel, affiché dans le résumé. */
  totalCount?: number;
  pageSize?: number;
  defaultDensity?: DataTableDensity;
  /** Mode consultation : masque sélection, actions et mentionne l'état. */
  readOnly?: boolean;
  searchable?: boolean;
  searchPlaceholder?: string;
  filters?: DataTableFilter[];
  enableSelection?: boolean;
  onSelectionChange?: (selectedIds: string[]) => void;
  bulkActions?: (
    selectedRows: TData[],
    clearSelection: () => void,
  ) => React.ReactNode;
  rowActions?: (row: TData) => React.ReactNode;
  /** Vue cartes affichée sous le point de rupture `md` (< 768 px). */
  renderMobileCard?: (row: TData) => React.ReactNode;
  /** Clé `sessionStorage` pour conserver recherche et filtres de la session. */
  persistKey?: string;
  className?: string;
};

type PersistedDataTableState = {
  globalFilter: string;
  columnFilters: ColumnFiltersState;
};

const STORAGE_PREFIX = "data-table:";
const SELECTION_COLUMN_ID = "__select";
const ACTIONS_COLUMN_ID = "__actions";
const ALL_FILTER_VALUE = "__all__";

function readPersistedState(key: string): PersistedDataTableState | null {
  if (typeof window === "undefined") return null;
  try {
    const raw = window.sessionStorage.getItem(STORAGE_PREFIX + key);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<PersistedDataTableState>;
    return {
      globalFilter:
        typeof parsed.globalFilter === "string" ? parsed.globalFilter : "",
      columnFilters: Array.isArray(parsed.columnFilters)
        ? parsed.columnFilters
        : [],
    };
  } catch {
    return null;
  }
}

function writePersistedState(key: string, state: PersistedDataTableState) {
  if (typeof window === "undefined") return;
  try {
    window.sessionStorage.setItem(
      STORAGE_PREFIX + key,
      JSON.stringify(state),
    );
  } catch {
    // Stockage indisponible (navigation privée, quota) : persistance optionnelle.
  }
}

export function DataTable<TData extends RowData>({
  columns,
  data,
  caption,
  getRowId,
  getRowLabel,
  emptyMessage = "Aucun élément à afficher.",
  entityLabel,
  totalCount,
  pageSize = 25,
  defaultDensity = "comfortable",
  readOnly = false,
  searchable = true,
  searchPlaceholder = "Rechercher…",
  filters,
  enableSelection = false,
  onSelectionChange,
  bulkActions,
  rowActions,
  renderMobileCard,
  persistKey,
  className,
}: DataTableProps<TData>) {
  const [sorting, setSorting] = React.useState<SortingState>([]);
  const [columnFilters, setColumnFilters] = React.useState<ColumnFiltersState>(
    [],
  );
  const [globalFilter, setGlobalFilter] = React.useState("");
  const [rowSelection, setRowSelection] = React.useState<RowSelectionState>({});
  const [pagination, setPagination] = React.useState<PaginationState>(() => ({
    pageIndex: 0,
    pageSize,
  }));
  const [density, setDensity] =
    React.useState<DataTableDensity>(defaultDensity);

  // Ajustement d'état lors d'un changement de données (motif React documenté) :
  // une nouvelle page source repart de la première page.
  const [previousData, setPreviousData] = React.useState(data);
  if (previousData !== data) {
    setPreviousData(data);
    if (pagination.pageIndex !== 0) {
      setPagination((previous) => ({ ...previous, pageIndex: 0 }));
    }
  }

  const selectionEnabled = enableSelection && !readOnly;

  const tableColumns = React.useMemo<DataTableColumnDef<TData>[]>(() => {
    const merged: DataTableColumnDef<TData>[] = [];

    if (selectionEnabled) {
      merged.push({
        id: SELECTION_COLUMN_ID,
        enableSorting: false,
        enableColumnFilter: false,
        enableGlobalFilter: false,
        header: ({ table }) => (
          <Checkbox
            aria-label="Sélectionner toutes les lignes de la page"
            checked={
              table.getIsAllPageRowsSelected()
                ? true
                : table.getIsSomePageRowsSelected()
                  ? "indeterminate"
                  : false
            }
            onCheckedChange={(checked) =>
              table.toggleAllPageRowsSelected(checked === true)
            }
          />
        ),
        cell: ({ row }) => (
          <Checkbox
            aria-label={`Sélectionner ${
              getRowLabel
                ? getRowLabel(row.original)
                : `la ligne ${row.index + 1}`
            }`}
            checked={row.getIsSelected()}
            disabled={!row.getCanSelect()}
            onCheckedChange={(checked) => row.toggleSelected(checked === true)}
          />
        ),
      });
    }

    for (const column of columns) {
      const columnId =
        column.id ??
        ("accessorKey" in column && typeof column.accessorKey === "string"
          ? column.accessorKey
          : undefined);
      const hasFilter =
        columnId !== undefined &&
        filters?.some((filter) => filter.id === columnId);
      if (hasFilter && !("filterFn" in column && column.filterFn)) {
        merged.push({
          ...column,
          filterFn: "equalsString",
        } as DataTableColumnDef<TData>);
      } else {
        merged.push(column);
      }
    }

    if (rowActions && !readOnly) {
      merged.push({
        id: ACTIONS_COLUMN_ID,
        enableSorting: false,
        enableColumnFilter: false,
        enableGlobalFilter: false,
        header: () => <span className="sr-only">Actions</span>,
        cell: ({ row }) => (
          <div className="flex justify-end">{rowActions(row.original)}</div>
        ),
      });
    }

    return merged;
  }, [columns, filters, selectionEnabled, readOnly, rowActions, getRowLabel]);

  const table = useTable({
    features: dataTableFeatures,
    data,
    columns: tableColumns,
    state: {
      sorting,
      columnFilters,
      globalFilter,
      rowSelection,
      pagination,
    },
    onSortingChange: setSorting,
    onColumnFiltersChange: setColumnFilters,
    onGlobalFilterChange: setGlobalFilter,
    onRowSelectionChange: setRowSelection,
    onPaginationChange: setPagination,
    getRowId,
    enableRowSelection: selectionEnabled,
    enableSubRowSelection: false,
    globalFilterFn: "includesString",
    autoResetPageIndex: true,
  });

  const pageCount = table.getPageCount();
  const pageRows = table.getRowModel().rows;
  const filteredRowCount = table.getRowCount();
  const selectedIds = React.useMemo(
    () => Object.keys(rowSelection).sort(),
    [rowSelection],
  );
  const selectedCount = selectedIds.length;
  const selectedRows = table
    .getSelectedRowModel()
    .rows.map((row) => row.original);
  const hasActiveFilters = globalFilter.trim() !== "" || columnFilters.length > 0;

  const clearSelection = React.useCallback(() => {
    setRowSelection({});
  }, []);

  const previousSelectionRef = React.useRef<string>("[]");
  React.useEffect(() => {
    const serialized = JSON.stringify(selectedIds);
    if (serialized === previousSelectionRef.current) return;
    previousSelectionRef.current = serialized;
    onSelectionChange?.(selectedIds);
  }, [selectedIds, onSelectionChange]);

  // Persistance de session (recherche + filtres) : lecture après hydratation
  // pour éviter tout écart serveur/client, écriture à chaque changement.
  const skipPersistRef = React.useRef(true);
  React.useEffect(() => {
    if (!persistKey) return;
    const restored = readPersistedState(persistKey);
    if (restored) {
      React.startTransition(() => {
        setGlobalFilter(restored.globalFilter);
        setColumnFilters(restored.columnFilters);
      });
    }
    skipPersistRef.current = true;
  }, [persistKey]);

  React.useEffect(() => {
    if (!persistKey) return;
    if (skipPersistRef.current) {
      skipPersistRef.current = false;
      return;
    }
    writePersistedState(persistKey, { globalFilter, columnFilters });
  }, [persistKey, globalFilter, columnFilters]);

  function resetPageIndex() {
    setPagination((previous) => ({ ...previous, pageIndex: 0 }));
  }

  function handleGlobalFilterChange(value: string) {
    setGlobalFilter(value);
    resetPageIndex();
  }

  function handleSortingToggle(column: {
    toggleSorting: (desc?: boolean, isMulti?: boolean) => void;
  }) {
    column.toggleSorting();
    resetPageIndex();
  }

  function resetFilters() {
    setGlobalFilter("");
    setColumnFilters([]);
    resetPageIndex();
  }

  const summaryCount = totalCount ?? filteredRowCount;
  const summaryLabel =
    summaryCount > 1 ? `${entityLabel ?? "élément"}s` : (entityLabel ?? "élément");
  const summary =
    pageCount > 1
      ? `${summaryCount} ${summaryLabel} · ${pageRows.length} affichés`
      : `${summaryCount} ${summaryLabel}`;

  const columnCount = table.getAllLeafColumns().length;

  return (
    <div
      data-slot="data-table"
      className={cn("w-full", className)}
      data-density={density}
    >
      <div
        data-slot="data-table-toolbar"
        className="mb-4 flex flex-wrap items-center justify-between gap-2"
      >
        <div className="flex flex-1 flex-wrap items-center gap-2">
          {searchable ? (
            <div className="relative w-full md:w-70">
              <Search
                aria-hidden="true"
                strokeWidth={1.9}
                className="pointer-events-none absolute top-1/2 left-4 size-4.5 -translate-y-1/2 text-texte-3"
              />
              <Input
                type="search"
                value={globalFilter}
                onChange={(event) =>
                  handleGlobalFilterChange(event.target.value)
                }
                placeholder={searchPlaceholder}
                aria-label="Rechercher dans le tableau"
                className="rounded-full border-transparent bg-structure pr-4 pl-11 text-small hover:border-transparent hover:bg-survol focus-visible:bg-fond md:h-10"
              />
            </div>
          ) : null}

          {filters?.map((filter) => {
            const column = table.getColumn(filter.id);
            if (!column) return null;
            const currentValue = column.getFilterValue();
            return (
              <Select
                key={filter.id}
                value={
                  typeof currentValue === "string" && currentValue !== ""
                    ? currentValue
                    : ALL_FILTER_VALUE
                }
                onValueChange={(value) => {
                  column.setFilterValue(
                    value === ALL_FILTER_VALUE ? undefined : value,
                  );
                  resetPageIndex();
                }}
              >
                <SelectTrigger
                  aria-label={filter.label}
                  className={cn(
                    "w-auto max-w-full gap-1.5 rounded-full border-transparent bg-survol pr-3.5 pl-4 text-small font-medium hover:border-transparent hover:bg-selection md:h-10",
                    typeof currentValue === "string" &&
                      currentValue !== "" &&
                      "bg-encre text-sur-encre hover:bg-encre focus-visible:outline-3 focus-visible:-outline-offset-3 focus-visible:outline-sur-encre [&>svg]:text-current",
                  )}
                >
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value={ALL_FILTER_VALUE}>Tous</SelectItem>
                  {filter.options.map((option) => (
                    <SelectItem key={option.value} value={option.value}>
                      {option.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            );
          })}

          {hasActiveFilters ? (
            <Button variant="ghost" onClick={resetFilters}>
              Réinitialiser les filtres
            </Button>
          ) : null}
        </div>

        <div className="flex items-center gap-2">
          {readOnly ? (
            <span className="text-caption font-medium text-texte-2">
              Lecture seule
            </span>
          ) : null}
          <Button
            variant="ghost"
            className="text-texte-2 hover:text-texte-1"
            onClick={() =>
              setDensity((previous) =>
                previous === "comfortable" ? "compact" : "comfortable",
              )
            }
          >
            Densité : {density === "comfortable" ? "confortable" : "compacte"}
          </Button>
        </div>
      </div>

      {selectionEnabled && selectedCount > 0 ? (
        <div
          data-slot="data-table-selection-bar"
          className="mb-4 flex min-h-14 flex-wrap items-center gap-3 rounded-lg bg-selection py-2 pr-2 pl-5"
        >
          <span
            role="status"
            className="text-small font-semibold text-sur-selection"
          >
            Sélection : {selectedCount}
          </span>
          {bulkActions ? (
            <div className="flex flex-wrap items-center gap-2">
              {bulkActions(selectedRows, clearSelection)}
            </div>
          ) : null}
        </div>
      ) : null}

      {renderMobileCard ? (
        <div data-slot="data-table-cards" className="md:hidden">
          {pageRows.length === 0 ? (
            <p className="py-8 text-center text-small text-texte-2">
              {emptyMessage}
            </p>
          ) : (
            pageRows.map((row) => (
              <article
                key={row.id}
                data-state={row.getIsSelected() ? "selected" : undefined}
                className="border-b border-separateur py-3 last:border-b-0 data-[state=selected]:bg-selection"
              >
                {selectionEnabled ? (
                  <div className="mb-2">
                    <Checkbox
                      aria-label={`Sélectionner ${
                        getRowLabel
                          ? getRowLabel(row.original)
                          : `la ligne ${row.index + 1}`
                      }`}
                      checked={row.getIsSelected()}
                      onCheckedChange={(checked) =>
                        row.toggleSelected(checked === true)
                      }
                    />
                  </div>
                ) : null}
                {renderMobileCard(row.original)}
              </article>
            ))
          )}
        </div>
      ) : null}

      <div className={cn(renderMobileCard && "hidden md:block")}>
        <Table data-density={density}>
          <TableCaption className="sr-only">{caption}</TableCaption>
          <TableHeader>
            {table.getHeaderGroups().map((headerGroup) => (
              <TableRow
                key={headerGroup.id}
                className="hover:bg-transparent"
              >
                {headerGroup.headers.map((header) => {
                  const sorted = header.column.getIsSorted();
                  const canSort = header.column.getCanSort();
                  return (
                    <TableHead
                      key={header.id}
                      aria-sort={
                        sorted === "asc"
                          ? "ascending"
                          : sorted === "desc"
                            ? "descending"
                            : undefined
                      }
                    >
                      {header.isPlaceholder ? null : canSort ? (
                        <button
                          type="button"
                          onClick={() => handleSortingToggle(header.column)}
                          className="-mx-1 inline-flex items-center gap-1 rounded-sm px-1 py-0.5 transition-colors hover:text-texte-1"
                        >
                          <table.FlexRender header={header} />
                          {sorted === "asc" ? (
                            <ArrowUp
                              aria-hidden="true"
                              className="size-4 shrink-0"
                            />
                          ) : sorted === "desc" ? (
                            <ArrowDown
                              aria-hidden="true"
                              className="size-4 shrink-0"
                            />
                          ) : (
                            <ChevronsUpDown
                              aria-hidden="true"
                              className="size-4 shrink-0 text-texte-3"
                            />
                          )}
                        </button>
                      ) : (
                        <table.FlexRender header={header} />
                      )}
                    </TableHead>
                  );
                })}
              </TableRow>
            ))}
          </TableHeader>
          <TableBody>
            {pageRows.length === 0 ? (
              <TableRow className="hover:bg-transparent">
                <TableCell
                  colSpan={Math.max(columnCount, 1)}
                  className="py-8 text-center text-texte-2"
                >
                  {emptyMessage}
                </TableCell>
              </TableRow>
            ) : (
              pageRows.map((row) => (
                <TableRow
                  key={row.id}
                  data-state={row.getIsSelected() ? "selected" : undefined}
                >
                  {row.getAllCells().map((cell) => (
                    <TableCell key={cell.id}>
                      <table.FlexRender cell={cell} />
                    </TableCell>
                  ))}
                </TableRow>
              ))
            )}
          </TableBody>
        </Table>
      </div>

      <div className="mt-3 flex flex-wrap items-center justify-between gap-3">
        <p className="text-small text-texte-2">{summary}</p>
        {pageCount > 1 ? (
          <nav
            aria-label="Pagination du tableau"
            className="flex items-center gap-1"
          >
            <span className="mr-2 text-small text-texte-2 tabular">
              Page {pagination.pageIndex + 1} sur {pageCount}
            </span>
            <Button
              variant="ghost"
              size="icone"
              className="text-texte-1"
              onClick={() => table.previousPage()}
              disabled={!table.getCanPreviousPage()}
            >
              <ChevronLeft aria-hidden="true" className="size-5" />
              <span className="sr-only">Précédent</span>
            </Button>
            <Button
              variant="ghost"
              size="icone"
              className="text-texte-1"
              onClick={() => table.nextPage()}
              disabled={!table.getCanNextPage()}
            >
              <ChevronRight aria-hidden="true" className="size-5" />
              <span className="sr-only">Suivant</span>
            </Button>
          </nav>
        ) : null}
      </div>
    </div>
  );
}
