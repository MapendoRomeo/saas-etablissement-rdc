"use client";

import * as React from "react";
import { useRouter } from "next/navigation";
import { Bell } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { formatDateHeure } from "@/lib/format";
import { cn } from "@/lib/utils";
import {
  lienInterne,
  useCompteurNonLues,
  useMarquerLue,
  useNotifications,
  useToutMarquerLu,
} from "./donnees";
import { PastilleCategorie } from "./pastille-categorie";

const DERNIERES = 6;

/**
 * Cloche de la barre d'outils : compteur de non-lues et derniers messages. La
 * liste n'est lue qu'à l'ouverture ; un échec du compteur laisse la cloche
 * utilisable.
 */
export function Cloche({ className }: { className?: string }) {
  const router = useRouter();
  const [ouverte, setOuverte] = React.useState(false);
  const compteur = useCompteurNonLues();
  const dernieres = useNotifications({
    actif: ouverte,
    fraicheur: 0,
    parametres: { page_size: DERNIERES },
  });
  const marquer = useMarquerLue();
  const toutMarquer = useToutMarquerLu();

  const nonLues = compteur.data?.unread ?? 0;
  const messages = dernieres.data?.items ?? [];

  return (
    <DropdownMenu open={ouverte} onOpenChange={setOuverte}>
      <DropdownMenuTrigger
        aria-label={
          nonLues > 0
            ? `Notifications, ${nonLues} non lue${nonLues > 1 ? "s" : ""}`
            : "Notifications"
        }
        className={cn("relative", className)}
      >
        <Bell aria-hidden="true" strokeWidth={1.75} className="size-5" />
        {nonLues > 0 ? (
          <span
            aria-hidden="true"
            className="absolute top-1.5 right-1 inline-flex min-w-4 items-center justify-center rounded-full bg-bouton-danger px-1 text-[11px] leading-4 font-semibold text-sur-bouton tabular"
          >
            {nonLues > 99 ? "99+" : nonLues}
          </span>
        ) : null}
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="end"
        className="w-[min(24rem,calc(100vw-1rem))] p-1.5"
      >
        <DropdownMenuLabel className="pt-2.5 pb-1.5 text-headline text-texte-1">
          Notifications
        </DropdownMenuLabel>
        {messages.map((message) => (
          <DropdownMenuItem
            key={message.id}
            className="items-start gap-3 py-2.5"
            onSelect={() => {
              if (!message.read_at) marquer.mutate(message.id);
              router.push(lienInterne(message.link) ?? "/notifications");
            }}
          >
            <PastilleCategorie
              categorie={message.category}
              nonLue={!message.read_at}
            />
            <span className="flex min-w-0 flex-1 flex-col">
              <span
                className={cn(
                  "line-clamp-2",
                  message.read_at ? "text-texte-2" : "font-semibold",
                )}
              >
                {message.read_at ? null : (
                  <>
                    <span className="sr-only">Non lue :</span>{" "}
                  </>
                )}
                {message.title}
              </span>
              <span className="line-clamp-2 text-caption text-texte-2">
                {message.body}
              </span>
              <span className="text-caption text-texte-3">
                {formatDateHeure(message.created_at)}
              </span>
            </span>
          </DropdownMenuItem>
        ))}
        {messages.length === 0 ? (
          <p role="status" className="px-3 py-3 text-small text-texte-2">
            {dernieres.error
              ? "Les notifications n'ont pas pu être chargées."
              : dernieres.isPending
                ? "Chargement…"
                : "Aucune notification."}
          </p>
        ) : null}
        <DropdownMenuSeparator />
        {nonLues > 0 ? (
          <DropdownMenuItem
            // Le menu reste ouvert : on voit la liste se mettre à jour.
            onSelect={(evenement) => {
              evenement.preventDefault();
              toutMarquer.mutate();
            }}
            disabled={toutMarquer.isPending}
          >
            Tout marquer comme lu
          </DropdownMenuItem>
        ) : null}
        <DropdownMenuItem onSelect={() => router.push("/notifications")}>
          Toutes les notifications
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
