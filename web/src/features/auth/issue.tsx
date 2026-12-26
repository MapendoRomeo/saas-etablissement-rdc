import type { ReactNode } from "react";
import { CircleAlert, Info } from "lucide-react";
import { Coche } from "@/features/auth/bouton-etape";
import { cn } from "@/lib/utils";

export type TonIssue = "succes" | "info" | "erreur";

export type IssueFinale = {
  ton: TonIssue;
  titre: string;
  description: string;
};

const TONS: Record<TonIssue, string> = {
  succes: "bg-succes-fond text-succes",
  info: "bg-info-fond text-info",
  erreur: "bg-danger-fond text-danger",
};

/** La ponctuation haute reste avec son mot : jamais « : » en début de ligne. */
const insecable = (texte: string) => texte.replace(/ (?=[:;?!])/g, "\u00a0");

/** Fin d'un parcours : ce qui s'est passé, puis la suite. */
export function Issue({
  issue: { ton, titre, description },
  children,
  slot = "issue-finale",
}: {
  issue: IssueFinale;
  /** Boutons ou liens : une issue n'est jamais un cul-de-sac. */
  children?: ReactNode;
  slot?: string;
}) {
  const Icone = ton === "info" ? Info : CircleAlert;
  return (
    <div className="flex flex-col gap-8">
      <div
        role={ton === "erreur" ? "alert" : "status"}
        data-slot={slot}
        className="flex flex-col gap-3"
      >
        <span
          aria-hidden="true"
          className={cn(
            "mb-3 inline-flex size-16 items-center justify-center rounded-full",
            TONS[ton],
          )}
        >
          {ton === "succes" ? (
            <Coche className="size-8" />
          ) : (
            <Icone strokeWidth={2} className="size-8" />
          )}
        </span>
        <h1 className="text-heading font-semibold text-balance text-texte-1">
          {titre}
        </h1>
        <p className="text-body text-balance break-words text-texte-2">
          {insecable(description)}
        </p>
      </div>
      {children ? <div className="flex flex-col gap-3">{children}</div> : null}
    </div>
  );
}
