"use client";

import * as React from "react";
import {
  Check,
  CircleAlert,
  CircleCheck,
  Copy,
  Info,
  TriangleAlert,
  type LucideIcon,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

export type TonAlerte = "info" | "succes" | "attention" | "danger";

const TONS: Record<TonAlerte, { fond: string; texte: string; icone: LucideIcon }> =
  {
    info: { fond: "bg-info-fond", texte: "text-info", icone: Info },
    succes: {
      fond: "bg-succes-fond",
      texte: "text-succes",
      icone: CircleCheck,
    },
    attention: {
      fond: "bg-alerte-fond",
      texte: "text-alerte",
      icone: TriangleAlert,
    },
    danger: { fond: "bg-danger-fond", texte: "text-danger", icone: CircleAlert },
  };

export type AlerteProps = {
  ton?: TonAlerte;
  titre: React.ReactNode;
  children?: React.ReactNode;
  /** Bouton ou lien qui permet d'agir sur la situation. */
  action?: React.ReactNode;
  className?: string;
};

/**
 * Bandeau persistant dans la page : consigne, avertissement ou lecture seule.
 * Pour confirmer une action réussie, préférer une notification.
 */
export function Alerte({
  ton = "info",
  titre,
  children,
  action,
  className,
}: AlerteProps) {
  const { fond, texte, icone: Icone } = TONS[ton];
  return (
    <div
      role={ton === "danger" ? "alert" : "status"}
      data-slot="alerte"
      className={cn(
        "flex flex-wrap items-center gap-x-4 gap-y-3 rounded-lg p-4 text-small",
        fond,
        className,
      )}
    >
      <span
        aria-hidden="true"
        className={cn(
          "inline-flex size-9 shrink-0 items-center justify-center self-start rounded-full bg-fond",
          texte,
        )}
      >
        <Icone strokeWidth={1.9} className="size-5" />
      </span>
      <div className="flex min-w-0 flex-1 basis-52 flex-col gap-0.5 break-words">
        <p className="font-semibold text-texte-1">{titre}</p>
        {children ? <div className="text-texte-2">{children}</div> : null}
      </div>
      {action ? <div className="shrink-0">{action}</div> : null}
    </div>
  );
}

/** Référence `request_id` à transmettre au support. */
export function ReferenceSupport({ requestId }: { requestId: string }) {
  const [copiee, setCopiee] = React.useState(false);
  return (
    <span className="inline-flex flex-wrap items-center gap-2 text-caption text-texte-2">
      Référence :
      <code className="font-mono text-texte-1">{requestId}</code>
      <Button
        variant="ghost"
        size="sm"
        className="h-7"
        onClick={() => {
          navigator.clipboard
            .writeText(requestId)
            .then(() => setCopiee(true))
            .catch(() => setCopiee(false));
        }}
      >
        {copiee ? (
          <Check aria-hidden="true" className="size-4" />
        ) : (
          <Copy aria-hidden="true" className="size-4" />
        )}
        {copiee ? "Copiée" : "Copier"}
      </Button>
    </span>
  );
}

export type AlerteErreurProps = {
  titre: string;
  details?: readonly string[];
  requestId?: string;
  action?: React.ReactNode;
  className?: string;
};

/** Échec d'une action : message, précisions et référence de support. */
export function AlerteErreur({
  titre,
  details = [],
  requestId,
  action,
  className,
}: AlerteErreurProps) {
  return (
    <Alerte ton="danger" titre={titre} action={action} className={className}>
      {details.length > 0 || requestId ? (
        <div className="flex flex-col gap-2">
          {details.length > 0 ? (
            <ul className="flex list-disc flex-col gap-1 pl-5">
              {details.map((detail) => (
                <li key={detail}>{detail}</li>
              ))}
            </ul>
          ) : null}
          {requestId ? <ReferenceSupport requestId={requestId} /> : null}
        </div>
      ) : null}
    </Alerte>
  );
}
