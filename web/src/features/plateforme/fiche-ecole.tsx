"use client";

/**
 * Fiche d'une école, côté plateforme (UX-PLT-04, UC-SAS-005) : qui elle est, qui en
 * répond, son offre, ses factures et l'historique de ses états. Tous les gestes sont ici ;
 * aucun ne montre ses données scolaires.
 */

import * as React from "react";
import Link from "next/link";
import { ChevronRight, History, Mail, Plus } from "lucide-react";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
  SectionPage,
} from "@/components/patterns/page";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { FormulaireSouscription } from "@/features/abonnements/abonnements";
import { Conditions } from "@/features/abonnements/conditions";
import { COLONNES_FACTURE } from "@/features/abonnements/factures";
import {
  AlerteAbonnement,
  useGestesAbonnement,
} from "@/features/abonnements/fiche-abonnement";
import {
  STATUTS_ABONNEMENT,
  pluriel,
  type Abonnement,
  type OffresEtModules,
} from "@/features/abonnements/types";
import { CopiePlateforme } from "@/features/donnees-ecole/copie-plateforme";
import {
  CHEMIN_ECOLES,
  TYPES_ECOLE,
  libelleEtape,
  nomPays,
  type FicheEcole,
} from "@/features/plateforme/donnees";
import { useChangementEtat } from "@/features/plateforme/etat-ecole";
import {
  RenvoiInvitation,
  peutRenvoyer,
  phraseInvitation,
} from "@/features/plateforme/invitation-administrateur";
import { StatutEcole } from "@/features/plateforme/statut-ecole";
import { useInvalider, useLecture } from "@/lib/api/requetes";
import { formatDate, formatDateHeure, formatNombre } from "@/lib/format";
import { usePermissions } from "@/lib/session";

/** Lien discret au bout d'un titre de section. */
function LienSection({ href, children }: { href: string; children: React.ReactNode }) {
  return (
    <Link
      href={href}
      className="inline-flex min-h-11 items-center gap-1 text-small font-semibold text-action underline-offset-4 hover:underline md:min-h-9"
    >
      {children}
      <ChevronRight aria-hidden="true" className="size-4" />
    </Link>
  );
}

function Courriel({ adresse }: { adresse: string }) {
  return (
    <a
      href={`mailto:${adresse}`}
      className="break-all text-action underline-offset-4 hover:underline"
    >
      {adresse}
    </a>
  );
}

/** À qui s'adresser : la direction inscrite, sinon la personne qui a fait la demande. */
function Contacts({ ecole }: { ecole: FicheEcole }) {
  const { application_contact: demande, first_invitation: invitation } = ecole;
  const phrase = phraseInvitation(invitation);
  return (
    <SectionPage titre="Responsables">
      <ListeDefinitions
        elements={[
          {
            libelle: "Direction",
            valeur:
              ecole.owners.length > 0 ? (
                <span className="flex flex-col">
                  {ecole.owners.map((adresse) => (
                    <Courriel key={adresse} adresse={adresse} />
                  ))}
                </span>
              ) : (
                (phrase ?? "Personne n'a encore de compte.")
              ),
          },
          ...(demande
            ? [
                {
                  libelle: "Demande d'inscription",
                  valeur: (
                    <span className="flex flex-col">
                      <span>
                        {demande.name}, {demande.role}
                      </span>
                      <a
                        href={`tel:${demande.phone.replaceAll(" ", "")}`}
                        className="text-action underline-offset-4 hover:underline"
                      >
                        {demande.phone}
                      </a>
                      <Courriel adresse={demande.email} />
                    </span>
                  ),
                },
                {
                  libelle: "Adresse",
                  valeur: `${demande.city}, ${demande.province}`,
                },
              ]
            : []),
        ]}
      />
    </SectionPage>
  );
}

function AbonnementDeLEcole({ ecole, abonnement }: { ecole: FicheEcole; abonnement: Abonnement }) {
  const catalogue = useLecture<OffresEtModules>(
    usePermissions().peut("saas.plan.manage") ? "/platform/plans" : null,
  ).data?.modules;
  const { boutons, feuille } = useGestesAbonnement(abonnement);
  const { libelle } = STATUTS_ABONNEMENT[abonnement.status];
  const noms = catalogue
    ?.filter(({ code }) => abonnement.modules.includes(code))
    .map(({ name }) => name)
    .join(", ");
  return (
    <SectionPage
      titre={`Abonnement ${libelle.toLowerCase()}`}
      actions={boutons}
    >
      <AlerteAbonnement abonnement={abonnement} />
      <Conditions abonnement={abonnement} />
      <ListeDefinitions
        elements={[
          {
            libelle: "Modules ouverts",
            valeur: noms || pluriel(abonnement.modules.length, "module", "modules"),
          },
        ]}
      />
      <LienSection href={`/plateforme/abonnements/${abonnement.id}`}>
        Historique de l&apos;abonnement
      </LienSection>
      {feuille}
      {abonnement.ended_at ? <Souscrire ecole={ecole} /> : null}
    </SectionPage>
  );
}

/** Abonner cette école, sans la rechercher dans une liste. */
function Souscrire({ ecole }: { ecole: FicheEcole }) {
  const { peut } = usePermissions();
  const [ouvert, setOuvert] = React.useState(false);
  if (!peut("saas.subscription.manage") || ecole.status === "archived") return null;
  return (
    <>
      <Button className="self-start" onClick={() => setOuvert(true)}>
        <Plus aria-hidden="true" className="size-4.5" />
        Abonner cette école
      </Button>
      <Sheet open={ouvert} onOpenChange={setOuvert}>
        <SheetContent titre="Abonner cette école" description={ecole.name}>
          <FormulaireSouscription ecole={ecole} surFin={() => setOuvert(false)} />
        </SheetContent>
      </Sheet>
    </>
  );
}

function Contenu({ ecole }: { ecole: FicheEcole }) {
  const { peut } = usePermissions();
  const invalider = useInvalider();
  const [renvoi, setRenvoi] = React.useState(false);
  const { actions, feuille } = useChangementEtat(ecole);
  const { invoices: factures, subscription: abonnement } = ecole;
  return (
    <>
      <EntetePage
        titre={ecole.name}
        contexte={[<StatutEcole key="statut" statut={ecole.status} />, ecole.domain]}
        actions={
          <MenuActions
            contour
            libelle="Actions sur l'école"
            actions={[
              ...actions,
              peut("saas.tenant.approve") &&
                peutRenvoyer(ecole) && {
                  libelle: "Renvoyer l'invitation",
                  icone: Mail,
                  surChoix: () => setRenvoi(true),
                },
              peut("saas.admin.manage") && {
                libelle: "Voir au journal",
                icone: History,
                href: `/plateforme/journal?tenant_id=${ecole.id}`,
              },
            ]}
          />
        }
      />
      <SectionPage titre="Identité">
        <ListeDefinitions
          elements={[
            {
              libelle: "Type",
              valeur: ecole.establishment_type
                ? TYPES_ECOLE[ecole.establishment_type]
                : "Non renseigné",
            },
            { libelle: "Pays", valeur: nomPays(ecole.country) ?? "Non renseigné" },
            { libelle: "Code", valeur: ecole.code },
            { libelle: "Créée le", valeur: formatDate(ecole.created_at) },
            {
              libelle: "Élèves inscrits",
              valeur: `${formatNombre(ecole.student_count)} cette année`,
            },
            { libelle: "Comptes actifs", valeur: formatNombre(ecole.account_count) },
          ]}
        />
      </SectionPage>
      <Contacts ecole={ecole} />
      {abonnement ? (
        <AbonnementDeLEcole ecole={ecole} abonnement={abonnement} />
      ) : (
        <SectionPage titre="Abonnement">
          <p className="text-small text-texte-2">
            Cette école n&apos;a pas d&apos;abonnement : tous les modules lui sont
            ouverts.
          </p>
          <Souscrire ecole={ecole} />
        </SectionPage>
      )}
      {factures ? (
        <SectionPage
          titre="Factures"
          actions={
            factures.total > factures.items.length ? (
              <LienSection href={`/plateforme/factures?tenant_id=${ecole.id}`}>
                Les {factures.total} factures
              </LienSection>
            ) : null
          }
        >
          {factures.items.length === 0 ? (
            <p className="text-small text-texte-2">
              Aucune facture n&apos;a été émise.
            </p>
          ) : (
            <Tableau
              legende="Dernières factures de l'école"
              lignes={factures.items}
              cle={(facture) => facture.id}
              href={(facture) => `/plateforme/factures/${facture.id}`}
              colonnes={COLONNES_FACTURE.map((colonne) => ({
                ...colonne,
                triable: false,
              }))}
            />
          )}
        </SectionPage>
      ) : null}
      <CopiePlateforme ecole={ecole} />
      <SectionPage titre="Historique">
        {ecole.history.length === 0 ? (
          <p className="text-small text-texte-2">
            Aucun changement d&apos;état n&apos;est inscrit au journal.
          </p>
        ) : (
          <Tableau
            legende="États successifs de l'école"
            lignes={ecole.history}
            cle={(etape) => etape.id}
            colonnes={[
              { cle: "etape", titre: "Changement", rendu: libelleEtape },
              {
                cle: "motif",
                titre: "Motif",
                rendu: (etape) => etape.reason ?? "—",
              },
              {
                cle: "auteur",
                titre: "Décidé par",
                mobile: "precision",
                rendu: (etape) =>
                  etape.automatic
                    ? "Échéance automatique"
                    : (etape.actor ?? "Compte inconnu"),
              },
              {
                cle: "date",
                titre: "Date",
                mobile: "valeur",
                rendu: (etape) => formatDateHeure(etape.created_at),
              },
            ]}
          />
        )}
      </SectionPage>
      {feuille}
      <Sheet open={renvoi} onOpenChange={setRenvoi}>
        <SheetContent titre="Renvoyer l'invitation" description={ecole.name}>
          <RenvoiInvitation
            tenantId={ecole.id}
            nom={ecole.name}
            email={ecole.first_invitation.email ?? ""}
            surRenvoi={() => void invalider(CHEMIN_ECOLES)}
          />
        </SheetContent>
      </Sheet>
    </>
  );
}

export function FicheDeLEcole({ id }: { id: string }) {
  const lecture = useLecture<FicheEcole>(`${CHEMIN_ECOLES}/${id}`);
  return (
    <CorpsPage largeur="fiche">
      {lecture.data ? null : <EntetePage titre="École" />}
      <EtatLecture
        lecture={lecture}
        titreErreur="La fiche de l'école n'a pas pu être chargée."
      >
        {(ecole) => <Contenu ecole={ecole} />}
      </EtatLecture>
    </CorpsPage>
  );
}
