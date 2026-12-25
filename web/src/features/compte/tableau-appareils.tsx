import type { ReactNode } from "react";
import { CircleCheck, Laptop, Smartphone } from "lucide-react";
import { StatusBadge } from "@/components/patterns/status-badge";
import {
  SOUS_LE_NOM,
  Tableau,
  type Colonne,
} from "@/components/patterns/tableau";
import { formatDate, formatTime } from "@/lib/format";

export type AppareilConnecte = {
  id: string;
  current: boolean;
  /** « Chrome · Windows », « Safari · iOS ». */
  device: string;
  agent: string | null;
  ip_address: string | null;
  created_at: string;
  last_activity_at: string;
  expires_at: string;
  tenant?: { tenant_name: string };
};

const TELEPHONE = /android|ios|iphone|ipad|mobile/i;

function Appareil({ device, agent, current, ip_address }: AppareilConnecte) {
  const Icone = TELEPHONE.test(device) ? Smartphone : Laptop;
  return (
    <span className="flex min-w-0 items-center gap-2 md:gap-3.5">
      <span
        aria-hidden="true"
        className="inline-flex size-10 shrink-0 items-center justify-center rounded-md bg-toile text-encre-toile"
      >
        <Icone strokeWidth={1.75} className="size-5" />
      </span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
          <span className="font-semibold text-texte-1 md:whitespace-nowrap">
            {device}
          </span>
          {current ? (
            <StatusBadge tone="info" icon={CircleCheck}>
              Session actuelle
            </StatusBadge>
          ) : null}
        </span>
        {agent ? (
          // Sans largeur propre : il prend la place qui reste, jamais plus.
          <span
            title={agent}
            className="block w-0 min-w-full truncate text-caption font-normal text-texte-3"
          >
            {agent}
          </span>
        ) : null}
        {/* Avant 1280 px, l'adresse n'a pas sa colonne : les dates et la commande
            ont besoin de la place. */}
        <span className="hidden text-caption font-normal text-texte-2 tabular md:max-xl:block">
          Adresse IP : {ip_address ?? "inconnue"}
        </span>
      </span>
    </span>
  );
}

/** À l'étroit, l'heure passe sous la date. */
function Moment({ iso }: { iso: string }) {
  return (
    <span className="tabular">
      <span className="whitespace-nowrap">{formatDate(iso)}</span>{" "}
      <span className="whitespace-nowrap text-texte-2">{formatTime(iso)}</span>
    </span>
  );
}

/** L'appareil qu'on a en main d'abord, puis le plus récemment utilisé. */
export function ordonnerAppareils<T extends AppareilConnecte>(
  appareils: readonly T[],
): T[] {
  return [...appareils].sort(
    (a, b) =>
      Number(b.current) - Number(a.current) ||
      b.last_activity_at.localeCompare(a.last_activity_at),
  );
}

/** Une ligne par appareil, l'actuel en premier. */
export function TableauAppareils<T extends AppareilConnecte>({
  legende,
  appareils,
  expiration = false,
  actions,
}: {
  legende: string;
  appareils: readonly T[];
  /** Ajoute la date où l'accès s'éteint de lui-même. */
  expiration?: boolean;
  actions?: (appareil: T) => ReactNode;
}) {
  const etablissement = appareils.some(({ tenant }) => tenant !== undefined);
  const colonnes: Colonne<T>[] = [
    {
      cle: "device",
      titre: "Appareil",
      rendu: (appareil) => <Appareil {...appareil} />,
    },
  ];
  if (etablissement) {
    colonnes.push({
      cle: "tenant",
      titre: "Établissement",
      rendu: ({ tenant }) => tenant?.tenant_name ?? "Inconnu",
    });
  }
  colonnes.push(
    {
      cle: "ip_address",
      titre: "Adresse IP",
      mobile: "precision",
      className: "hidden xl:table-cell",
      rendu: ({ ip_address }) => (
        <span className="tabular">{ip_address ?? "Inconnue"}</span>
      ),
    },
    {
      cle: "created_at",
      titre: "Connecté depuis",
      mobile: "precision",
      rendu: ({ created_at }) => <Moment iso={created_at} />,
    },
    {
      cle: "last_activity_at",
      titre: "Dernière activité",
      mobile: "precision",
      rendu: ({ last_activity_at }) => <Moment iso={last_activity_at} />,
    },
  );
  if (expiration) {
    colonnes.push({
      cle: "expires_at",
      titre: "Expire le",
      mobile: "precision",
      rendu: ({ expires_at }) => <Moment iso={expires_at} />,
    });
  }
  return (
    <Tableau
      legende={legende}
      className={SOUS_LE_NOM}
      colonnes={colonnes}
      lignes={ordonnerAppareils(appareils)}
      cle={({ id }) => id}
      actions={actions}
    />
  );
}
