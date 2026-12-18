import * as React from "react";
import { cn } from "@/lib/utils";

/**
 * Primitives de tableau accessibles (guide frontend § B.6) :
 * `<caption>`, `scope="col"` par défaut, en-tête `neutral.100`, séparateurs
 * `neutral.200`, survol et sélection `brand.50`, chiffres tabulaires via `.tabular`.
 * Densité pilotée par `data-density="comfortable | compact"` sur `<Table>`
 * (44 px / 36 px de hauteur de ligne).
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
      className={cn("[&_tr]:border-b [&_tr]:border-neutral-200", className)}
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
        "border-t border-neutral-200 bg-neutral-50 font-medium",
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
        "border-b border-neutral-200 transition-colors hover:bg-brand-50 data-[state=selected]:bg-brand-50",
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
        "h-11 whitespace-nowrap bg-neutral-100 px-4 text-left align-middle text-small font-medium text-neutral-700 group-data-[density=compact]/table:h-9",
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
        "px-4 py-3 align-middle text-small text-neutral-950 group-data-[density=compact]/table:py-2",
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
      className={cn("mt-4 text-small text-neutral-700", className)}
      {...props}
    />
  );
}
