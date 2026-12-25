"use client";

import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { Check, CheckCheck } from "lucide-react";
import { ChoixSegmente } from "@/components/patterns/choix-segmente";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Button } from "@/components/ui/button";
import { formatTime } from "@/lib/format";
import { remplacerParametres } from "@/lib/navigation/url";
import { cn } from "@/lib/utils";
import {
  lienInterne,
  useMarquerLue,
  useNotifications,
  useToutMarquerLu,
} from "./donnees";
import { parJour } from "./jours";
import { PastilleCategorie } from "./pastille-categorie";
import type { NotificationRecue } from "./types";

const PAR_PAGE = 25;

/** Boîte de notifications : filtre et page vivent dans l'URL. */
export function BoiteNotifications() {
  const recherche = useSearchParams();
  const nonLuesSeules = recherche.get("vue") === "non-lues";
  const page = Math.max(1, Number(recherche.get("page")) || 1);
  const lecture = useNotifications({
    garderPrecedent: true,
    parametres: {
      unread: nonLuesSeules || undefined,
      page,
      page_size: PAR_PAGE,
    },
  });
  const marquer = useMarquerLue();
  const toutMarquer = useToutMarquerLu();
  const nonLues = lecture.data?.unread ?? 0;
  const pages = Math.max(1, Math.ceil((lecture.data?.total ?? 0) / PAR_PAGE));
  const echec = marquer.error ?? toutMarquer.error;

  return (
    <div className="flex flex-col gap-6">
      <div className="flex max-w-4xl flex-wrap items-center justify-between gap-3">
        <ChoixSegmente
          libelle="Notifications affichées"
          segments={[
            { valeur: "toutes", libelle: "Toutes" },
            { valeur: "non-lues", libelle: "Non lues" },
          ]}
          valeur={nonLuesSeules ? "non-lues" : "toutes"}
          surChangement={(valeur) =>
            remplacerParametres({
              vue: valeur === "non-lues" ? valeur : null,
              page: null,
            })
          }
        />
        <div className="flex items-center gap-3">
          <p role="status" className="text-small text-texte-2 tabular">
            {lecture.data
              ? nonLues === 0
                ? "Tout est lu"
                : `${nonLues} non lue${nonLues > 1 ? "s" : ""}`
              : ""}
          </p>
          {nonLues > 0 ? (
            <Button
              variant="secondary"
              loading={toutMarquer.isPending}
              loadingText="Mise à jour…"
              onClick={() => toutMarquer.mutate()}
            >
              <CheckCheck aria-hidden="true" className="size-4.5" />
              Tout marquer comme lu
            </Button>
          ) : null}
        </div>
      </div>

      {echec ? (
        <p role="alert" className="text-small text-danger">
          {echec.message}
        </p>
      ) : null}

      <EtatLecture
        lecture={lecture}
        titreErreur="Les notifications n'ont pas pu être chargées."
        estVide={(donnees) => donnees.items.length === 0}
        vide={
          nonLuesSeules ? (
            <EmptyState
              title="Aucune notification non lue."
              action={
                <Button
                  variant="secondary"
                  onClick={() => remplacerParametres({ vue: null, page: null })}
                >
                  Voir toutes les notifications
                </Button>
              }
            />
          ) : (
            <EmptyState
              title="Aucune notification pour l'instant."
              description="Les annonces de l'établissement et les événements qui vous concernent apparaîtront ici."
            />
          )
        }
      >
        {(donnees) => (
          <div className="flex max-w-4xl flex-col gap-8">
            {parJour(donnees.items).map(({ titre, notifications }) => (
              <section key={titre} aria-label={titre}>
                <h2 className="pb-1.5 text-title font-semibold">{titre}</h2>
                <ul aria-label={`Notifications : ${titre}`}>
                  {notifications.map((notification) => (
                    <LigneNotification
                      key={notification.id}
                      notification={notification}
                      surLecture={() => {
                        if (!notification.read_at) {
                          marquer.mutate(notification.id);
                        }
                      }}
                    />
                  ))}
                </ul>
              </section>
            ))}
          </div>
        )}
      </EtatLecture>

      {pages > 1 ? (
        <nav
          aria-label="Pagination"
          className="flex max-w-4xl items-center justify-between gap-3 md:justify-end"
        >
          <span className="text-small text-texte-2 tabular">
            Page {page} sur {pages}
          </span>
          <div className="flex gap-2">
            <Button
              variant="secondary"
              disabled={page <= 1}
              onClick={() => remplacerParametres({ page: String(page - 1) })}
            >
              Précédent
            </Button>
            <Button
              variant="secondary"
              disabled={page >= pages}
              onClick={() => remplacerParametres({ page: String(page + 1) })}
            >
              Suivant
            </Button>
          </div>
        </nav>
      ) : null}
    </div>
  );
}

function LigneNotification({
  notification,
  surLecture,
}: {
  notification: NotificationRecue;
  surLecture: () => void;
}) {
  const lue = notification.read_at !== null;
  const lien = lienInterne(notification.link);
  const titre = (
    <>
      {lue ? null : (
        <>
          <span className="sr-only">Non lue :</span>{" "}
        </>
      )}
      {notification.title}
    </>
  );
  return (
    <li
      className={cn(
        "relative -mx-3 flex items-start gap-3.5 rounded-lg px-3 py-3 transition-colors",
        lien && "hover:bg-structure active:bg-survol",
      )}
    >
      <PastilleCategorie categorie={notification.category} nonLue={!lue} />
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <p
          className={cn(
            "text-body",
            lue ? "text-texte-1" : "font-semibold text-texte-1",
          )}
        >
          {lien ? (
            <Link
              href={lien}
              onClick={surLecture}
              className="after:absolute after:inset-0 after:rounded-lg"
            >
              {titre}
            </Link>
          ) : (
            titre
          )}
        </p>
        <p className="max-w-texte text-small whitespace-pre-line text-texte-2">
          {notification.body}
        </p>
        <p className="text-caption text-texte-3 tabular">
          {notification.type_label === notification.title
            ? null
            : `${notification.type_label} · `}
          <time dateTime={notification.created_at}>
            {formatTime(notification.created_at)}
          </time>
        </p>
      </div>
      {lue ? null : (
        <Button
          variant="ghost"
          size="icone"
          className="relative z-1"
          onClick={surLecture}
          aria-label={`Marquer « ${notification.title} » comme lue`}
          title="Marquer comme lue"
        >
          <Check aria-hidden="true" className="size-4.5" />
        </Button>
      )}
    </li>
  );
}
