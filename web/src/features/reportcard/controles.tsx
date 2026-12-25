"use client";

import * as React from "react";
import Link from "next/link";
import { CircleAlert, CircleCheck, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import type { Controle, Controles } from "./types";

/** Élèves montrés d'emblée ; les autres sur demande. */
const APERCU = 6;

function LigneControle({
  controle,
  bloquant,
}: {
  controle: Controle;
  bloquant: boolean;
}) {
  const [tout, setTout] = React.useState(false);
  const Icone = bloquant ? CircleAlert : TriangleAlert;
  const visibles = tout ? controle.students : controle.students.slice(0, APERCU);
  const caches = controle.students.length - visibles.length;
  return (
    <li className="flex flex-wrap items-start gap-x-4 gap-y-2 border-b border-separateur py-3 last:border-b-0">
      <span
        aria-hidden="true"
        className={cn(
          "inline-flex h-7 w-28 shrink-0 items-center gap-1.5 rounded-full px-2.5 text-caption font-semibold",
          bloquant ? "bg-danger-fond text-danger" : "bg-alerte-fond text-alerte",
        )}
      >
        <Icone strokeWidth={1.9} className="size-4 shrink-0" />
        {bloquant ? "Bloquant" : "À vérifier"}
      </span>
      <div className="flex min-w-0 flex-1 basis-52 flex-col gap-1 pt-1 text-small">
        <p>
          <span className="sr-only">
            {bloquant ? "Bloquant : " : "À vérifier : "}
          </span>
          {controle.message}
        </p>
        {visibles.length > 0 ? (
          <p className="text-caption text-texte-2">
            {visibles.map((eleve) => eleve.display_name).join(", ")}
            {caches > 0 ? (
              <>
                {" "}
                <button
                  type="button"
                  onClick={() => setTout(true)}
                  className="font-medium text-action hover:underline"
                >
                  et {caches} de plus
                </button>
              </>
            ) : null}
          </p>
        ) : null}
      </div>
      {controle.href ? (
        <Button asChild variant="ghost" size="sm" className="shrink-0">
          <Link href={controle.href}>
            Corriger
            <span className="sr-only"> : {controle.message}</span>
          </Link>
        </Button>
      ) : null}
    </li>
  );
}

/** Ce qui empêche de publier, puis ce qui mérite un regard. */
export function ListeControles({ controles }: { controles: Controles }) {
  const { blocking: bloquants, warnings: avertissements } = controles;
  if (bloquants.length + avertissements.length === 0) {
    return (
      <p className="flex items-center gap-2 text-small text-texte-2">
        <CircleCheck
          aria-hidden="true"
          strokeWidth={1.75}
          className="size-4.5 text-succes"
        />
        Rien ne bloque la publication.
      </p>
    );
  }
  return (
    <ul className="flex flex-col">
      {bloquants.map((controle) => (
        <LigneControle key={controle.code} controle={controle} bloquant />
      ))}
      {avertissements.map((controle) => (
        <LigneControle
          key={controle.code}
          controle={controle}
          bloquant={false}
        />
      ))}
    </ul>
  );
}
