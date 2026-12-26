"use client";

import * as React from "react";
import Link from "next/link";
import { Contact, Link2, Mail } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { MenuActions } from "@/components/patterns/menu-actions";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import type { Colonne } from "@/components/patterns/tableau";
import {
  DialogueInvitation,
  DialogueVerification,
  PanneauCoordonnees,
} from "@/features/eleves/dialogues-tuteur";
import { EtatCompte } from "@/features/eleves/etat-compte";
import {
  DESCRIPTION_INVITATION_TUTEUR,
  EtatVerification,
} from "@/features/eleves/section-tuteurs";
import {
  LIBELLES_RELATION,
  formatTelephone,
  lienTelephone,
} from "@/features/eleves/libelles";
import { LIGNES_DE_PERSONNES, Personne } from "@/features/eleves/personne";
import type { Enfant, Tuteur } from "@/features/eleves/types";
import { usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";

function LienTelephone({
  numero,
  className,
}: {
  numero: string;
  className?: string;
}) {
  return (
    <a
      href={lienTelephone(numero)}
      className={cn(
        "font-medium tabular underline-offset-4 hover:underline",
        className,
      )}
    >
      {formatTelephone(numero)}
    </a>
  );
}

const COLONNES: readonly Colonne<Tuteur>[] = [
  {
    cle: "name",
    titre: "Tuteur",
    triable: true,
    className: "font-semibold",
    rendu: (t) => <Personne nom={t.person.display_name} />,
  },
  {
    cle: "phone",
    titre: "Téléphone",
    triable: true,
    // Au téléphone, le numéro se lit sous le nom, prêt à être appelé.
    mobile: "titre",
    className: "whitespace-nowrap",
    rendu: (t) =>
      t.phone ? (
        <LienTelephone
          numero={t.phone}
          className="max-md:relative max-md:inline-flex max-md:min-h-8 max-md:items-center max-md:text-small max-md:text-action max-md:after:absolute max-md:after:-inset-x-2 max-md:after:-inset-y-1.5"
        />
      ) : (
        <span className="text-texte-3 max-md:text-small max-md:font-normal">
          Aucun
          {/* Au téléphone, la colonne n'a plus de titre. */}
          <span className="md:hidden"> numéro</span>
        </span>
      ),
  },
  {
    cle: "children",
    titre: "Enfants",
    triable: true,
    rendu: (t) => (
      <ul className="flex flex-col gap-0.5 max-md:gap-2">
        {t.children.map((enfant) => (
          <li key={enfant.link_id}>
            <Link
              href={`/eleves/${enfant.student.id}`}
              className="font-medium text-action underline-offset-4 hover:underline"
            >
              {enfant.student.display_name}
            </Link>
            {/* Au téléphone, la classe tient sur sa propre ligne. */}
            <span className="text-texte-2 max-md:block">
              <span className="max-md:hidden"> · </span>
              {enfant.class?.display_name ?? "sans classe"}
            </span>
          </li>
        ))}
        {t.children.length === 0 ? (
          <li className="text-texte-3">Aucun</li>
        ) : null}
      </ul>
    ),
  },
  {
    cle: "verified",
    titre: "Lien",
    mobile: "masquee",
    secondaire: true,
    rendu: (t) =>
      t.children.length > 0 ? (
        <EtatVerification
          court
          verifie={t.children.every((enfant) => enfant.verified)}
        />
      ) : null,
  },
  {
    cle: "account",
    titre: "Accès",
    triable: true,
    mobile: "precision",
    rendu: (t) => <EtatCompte compte={t.account} />,
  },
];

type Action =
  | { type: "coordonnees" | "inviter"; tuteur: Tuteur }
  | { type: "verifier"; tuteur: Tuteur; enfant: Enfant };

export function ListeFamilles() {
  const { peut, peutTout } = usePermissions();
  const [action, setAction] = React.useState<Action | null>(null);
  const liste = useListe<Tuteur>("/guardians", {
    filtres: ["account", "unverified"],
  });
  const modifiable = peut("parent.link.manage");
  const peutInviter = peutTout(["parent.link.manage", "user.create"]);
  const fermer = () => setAction(null);
  return (
    <CorpsPage>
      <EntetePage titre="Familles" precision="tuteurs et enfants" />
      <TableauListe
        liste={liste}
        legende="Tuteurs et leurs enfants"
        entite={{ singulier: "tuteur", pluriel: "tuteurs" }}
        recherche="Nom ou téléphone"
        filtres={[
          {
            cle: "account",
            libelle: "Accès",
            options: [
              { valeur: "none", libelle: "Sans accès" },
              { valeur: "invited", libelle: "Invité" },
              { valeur: "active", libelle: "Actif" },
            ],
          },
          {
            cle: "unverified",
            libelle: "Lien",
            options: [
              { valeur: "true", libelle: "À vérifier" },
              { valeur: "false", libelle: "Vérifié" },
            ],
          },
        ]}
        className={LIGNES_DE_PERSONNES}
        cle={(tuteur) => tuteur.id}
        colonnes={COLONNES}
        actions={
          modifiable
            ? (tuteur) => (
                <MenuActions
                  libelle={`Actions pour ${tuteur.person.display_name}`}
                  actions={[
                    {
                      libelle: "Modifier les coordonnées",
                      icone: Contact,
                      surChoix: () => setAction({ type: "coordonnees", tuteur }),
                    },
                    ...tuteur.children
                      .filter((enfant) => !enfant.verified)
                      .map((enfant) => ({
                        libelle: `Vérifier le lien avec ${enfant.student.display_name}`,
                        icone: Link2,
                        surChoix: () =>
                          setAction({ type: "verifier", tuteur, enfant }),
                      })),
                    peutInviter &&
                      tuteur.account.status !== "active" &&
                      tuteur.children.some((enfant) => enfant.verified) && {
                        libelle:
                          tuteur.account.status === "invited"
                            ? "Renvoyer l'invitation"
                            : "Inviter",
                        icone: Mail,
                        surChoix: () => setAction({ type: "inviter", tuteur }),
                      },
                  ]}
                />
              )
            : undefined
        }
        vide={
          <EmptyState
            title="Aucun tuteur n'est encore enregistré."
            description="Les tuteurs s'ajoutent lors de l'inscription d'un élève ou depuis sa fiche."
          />
        }
      />
      {action?.type === "coordonnees" ? (
        <PanneauCoordonnees
          tuteurId={action.tuteur.id}
          surFermeture={fermer}
        />
      ) : null}
      {action?.type === "inviter" ? (
        <DialogueInvitation
          chemin={`/guardians/${action.tuteur.id}/account`}
          nom={action.tuteur.person.display_name}
          emailPropose={action.tuteur.account.email ?? action.tuteur.email}
          description={DESCRIPTION_INVITATION_TUTEUR}
          surFermeture={fermer}
        />
      ) : null}
      {action?.type === "verifier" ? (
        <DialogueVerification
          lien={{
            link_id: action.enfant.link_id,
            tuteur: action.tuteur.person.display_name,
            eleve: action.enfant.student.display_name,
            relation: LIBELLES_RELATION[action.enfant.relationship_type],
          }}
          compteActif={action.tuteur.account.status === "active"}
          surFermeture={fermer}
        />
      ) : null}
    </CorpsPage>
  );
}
