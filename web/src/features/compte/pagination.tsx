import { Button } from "@/components/ui/button";

/** Page précédente et suivante ; absente quand tout tient sur une page. */
export function Pagination({
  libelle,
  page,
  pages,
  surPage,
}: {
  libelle: string;
  page: number;
  pages: number;
  surPage: (page: number) => void;
}) {
  // Une liste qui raccourcit peut laisser sur une page vide : il faut en revenir.
  if (pages <= 1 && page <= 1) return null;
  return (
    <nav
      aria-label={libelle}
      className="flex items-center justify-between gap-3 pt-1 md:justify-end"
    >
      <span className="text-small text-texte-2 tabular">
        Page {page} sur {Math.max(page, pages)}
      </span>
      <div className="flex gap-2">
        <Button
          type="button"
          variant="secondary"
          disabled={page <= 1}
          onClick={() => surPage(page - 1)}
        >
          Précédent
        </Button>
        <Button
          type="button"
          variant="secondary"
          disabled={page >= pages}
          onClick={() => surPage(page + 1)}
        >
          Suivant
        </Button>
      </div>
    </nav>
  );
}
