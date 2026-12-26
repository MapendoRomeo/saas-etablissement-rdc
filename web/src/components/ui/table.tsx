import * as React from "react";
import { cn } from "@/lib/utils";

/**
 * Primitives de tableau accessibles (guide frontend § B.6) :
 * `<caption>`, `scope="col"` par défaut, en-tête sans fond, séparateurs seuls,
 * chiffres tabulaires via `.tabular`. Même allure que `Tableau`.
 * Densité pilotée par `data-density="comfortable | compact"` sur `<Table>`
 * (52 px / 40 px de hauteur de ligne).
 */
export function Table({ className, ...props }: React.ComponentProps<"table">) {
  return (
    <div
      data-slot="table-container"
      className="relative w-full overflow-x-auto"
    >
      <table
        data-slot="table"
        className={cn(
          "group/table w-full border-collapse text-small",
          className,
        )}
        {...props}
      />
    </div>
  );
}

export function TableHeader({
  className,
  ...props
}: React.ComponentProps<"thead">) {
  return (
    <thead
      data-slot="table-header"
      className={cn("[&_tr]:border-b [&_tr]:border-separateur", className)}
      {...props}
    />
  );
}

export function TableBody({
  className,
  ...props
}: React.ComponentProps<"tbody">) {
  return (
    <tbody
      data-slot="table-body"
      className={cn("[&_tr:last-child]:border-0", className)}
      {...props}
    />
  );
}

export function TableFooter({
  className,
  ...props
}: React.ComponentProps<"tfoot">) {
  return (
    <tfoot
      data-slot="table-footer"
      className={cn(
        "bg-structure font-semibold",
        className,
      )}
      {...props}
    />
  );
}

export function TableRow({
  className,
  ...props
}: React.ComponentProps<"tr">) {
  return (
    <tr
      data-slot="table-row"
      className={cn(
        "border-b border-separateur transition-colors duration-100 hover:bg-structure data-[state=selected]:bg-selection",
        className,
      )}
      {...props}
    />
  );
}

export function TableHead({
  className,
  scope = "col",
  ...props
}: React.ComponentProps<"th">) {
  return (
    <th
      data-slot="table-head"
      scope={scope}
      className={cn(
        "h-10 px-3 text-left align-middle text-caption font-medium whitespace-nowrap text-texte-2 first:pl-0 last:pr-0",
        className,
      )}
      {...props}
    />
  );
}

export function TableCell({
  className,
  ...props
}: React.ComponentProps<"td">) {
  return (
    <td
      data-slot="table-cell"
      className={cn(
        "h-13 px-3 py-2 align-middle text-small text-texte-1 first:pl-0 last:pr-0 group-data-[density=compact]/table:h-10 group-data-[density=compact]/table:py-1",
        className,
      )}
      {...props}
    />
  );
}

export function TableCaption({
  className,
  ...props
}: React.ComponentProps<"caption">) {
  return (
    <caption
      data-slot="table-caption"
      className={cn("mt-4 text-small text-texte-2", className)}
      {...props}
    />
  );
}
