"use client";

import * as React from "react";
import {
  CircleAlert,
  CircleCheck,
  Contact,
  Link2,
  Mail,
  Pencil,
  Phone,
  UserMinus,
} from "lucide-react";
import { Initiales } from "@/components/patterns/initiales";
import { MenuActions } from "@/components/patterns/menu-actions";
import { SectionPage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { EtatCompte } from "@/features/eleves/etat-compte";
import {
  DialogueInvitation,
  DialogueLien,
  DialogueRetrait,
  DialogueVerification,
  PanneauAjoutTuteur,
  PanneauCoordonnees,
} from "@/features/eleves/dialogues-tuteur";
import {
  LIBELLES_RELATION,
  formatTelephone,
  lienTelephone,
} from "@/features/eleves/libelles";
import type { Eleve, LienTuteur } from "@/features/eleves/types";
import { usePermissions } from "@/lib/session";

export const DESCRIPTION_INVITATION_TUTEUR =
  "Le tuteur recevra un lien pour créer son compte. Il verra les notes publiées, les présences et les frais des enfants dont le lien est vérifié.";

export function EtatVerification({
  verifie,
  court = false,
}: {
  verifie: boolean;
  /** Sous un titre « Lien », qui dit déjà de quoi il s'agit. */
  court?: boolean;
}) {
  return verifie ? (
    <Statut ton="success" icone={CircleCheck}>
      {court ? "Vérifié" : "Lien vérifié"}
    </Statut>
  ) : (
    <Statut ton="warning" icone={CircleAlert}>
      {court ? "À vérifier" : "Lien à vérifier"}
    </Statut>
  );
}

type Action = {
  type: "verifier" | "inviter" | "coordonnees" | "lien" | "retirer";
  lien: LienTuteur;
};

/** Tuteurs d'un élève : coordonnées, vérification du lien et accès. */
export function SectionTuteurs({ eleve }: { eleve: Eleve }) {
  const { peut, peutTout } = usePermissions();
  const [ajout, setAjout] = React.useState(false);
  const [action, setAction] = React.useState<Action | null>(null);
  const modifiable = peut("parent.link.manage") && eleve.status !== "archived";
  const peutInviter = peutTout(["parent.link.manage", "user.create"]);
  const fermer = () => setAction(null);

  if (!eleve.guardians_visible) return null;
  const cible = action && {
    link_id: action.lien.link_id,
    tuteur: action.lien.person.display_name,
    eleve: eleve.display_name,
    relation: LIBELLES_RELATION[action.lien.relationship_type],
  };
  return (
    <SectionPage
      titre="Tuteurs"
      actions={
        modifiable ? (
          <Button
            variant="ghost"
            size="sm"
            className="-my-1"
            onClick={() => setAjout(true)}
          >
            Ajouter un tuteur
          </Button>
        ) : null
      }
    >
      {eleve.guardians.length === 0 ? (
        <Statut
          ton="warning"
          icone={CircleAlert}
          className="text-small whitespace-normal"
        >
          Aucun tuteur n&apos;est rattaché à cet élève.
        </Statut>
      ) : (
        <ul className="flex flex-col gap-6 pt-1">
          {eleve.guardians.map((lien) => {
            const nom = lien.person.display_name;
            const sansAcces = lien.account.status !== "active";
            return (
              <li key={lien.link_id} className="flex items-start gap-3">
                <Initiales nom={nom} className="size-11 text-small" />
                <div className="flex min-w-0 flex-1 flex-col gap-2 text-small">
                  <div>
                    <p className="text-headline font-semibold text-texte-1">
                      {nom}
                    </p>
                    <p className="text-texte-2">
                      {[
                        LIBELLES_RELATION[lien.relationship_type],
                        lien.is_primary ? "tuteur principal" : null,
                        lien.is_legal ? "responsable légal" : null,
                        lien.occupation,
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </p>
                  </div>
                  {lien.phone || lien.email ? (
                    <p className="flex flex-wrap items-center gap-x-4 gap-y-1">
                      {lien.phone ? (
                        <a
                          href={lienTelephone(lien.phone)}
                          className="inline-flex min-h-11 items-center gap-2 rounded-full bg-survol px-4 font-semibold text-texte-1 tabular transition-colors hover:bg-selection md:min-h-9 pointer-coarse:min-h-11"
                        >
                          <Phone
                            aria-hidden="true"
                            strokeWidth={1.9}
                            className="size-4 text-action"
                          />
                          {formatTelephone(lien.phone)}
                        </a>
                      ) : null}
                      {lien.email ? (
                        <a
                          href={`mailto:${lien.email}`}
                          className="break-all text-action hover:underline"
                        >
                          {lien.email}
                        </a>
                      ) : null}
                    </p>
                  ) : (
                    <p className="text-texte-3">Aucune coordonnée</p>
                  )}
                  <div className="flex flex-wrap gap-x-4 gap-y-1">
                    <EtatVerification verifie={lien.verified} />
                    <EtatCompte compte={lien.account} />
                  </div>
                  {modifiable && !lien.verified ? (
                    <div>
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => setAction({ type: "verifier", lien })}
                      >
                        Vérifier le lien
                      </Button>
                    </div>
                  ) : modifiable &&
                    peutInviter &&
                    lien.account.status === "none" ? (
                    <div>
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => setAction({ type: "inviter", lien })}
                      >
                        Inviter
                      </Button>
                    </div>
                  ) : null}
                </div>
                {modifiable ? (
                  <MenuActions
                    libelle={`Actions pour ${nom}`}
                    actions={[
                      {
                        libelle: "Modifier les coordonnées",
                        icone: Contact,
                        surChoix: () =>
                          setAction({ type: "coordonnees", lien }),
                      },
                      {
                        libelle: "Modifier le lien",
                        icone: Pencil,
                        surChoix: () => setAction({ type: "lien", lien }),
                      },
                      !lien.verified && {
                        libelle: "Vérifier le lien",
                        icone: Link2,
                        surChoix: () => setAction({ type: "verifier", lien }),
                      },
                      lien.verified &&
                        sansAcces &&
                        peutInviter && {
                          libelle:
                            lien.account.status === "invited"
                              ? "Renvoyer l'invitation"
                              : "Inviter",
                          icone: Mail,
                          surChoix: () => setAction({ type: "inviter", lien }),
                        },
                      {
                        libelle: "Retirer le tuteur",
                        icone: UserMinus,
                        destructive: true,
                        surChoix: () => setAction({ type: "retirer", lien }),
                      },
                    ]}
                  />
                ) : null}
              </li>
            );
          })}
        </ul>
      )}

      {ajout ? (
        <PanneauAjoutTuteur
          eleve={eleve}
          premier={eleve.guardians.length === 0}
          surFermeture={() => setAjout(false)}
        />
      ) : null}
      {action?.type === "verifier" && cible ? (
        <DialogueVerification
          lien={cible}
          compteActif={action.lien.account.status === "active"}
          surFermeture={fermer}
        />
      ) : null}
      {action?.type === "retirer" && cible ? (
        <DialogueRetrait
          lien={cible}
          compteActif={action.lien.account.status === "active"}
          surFermeture={fermer}
        />
      ) : null}
      {action?.type === "coordonnees" ? (
        <PanneauCoordonnees
          tuteurId={action.lien.guardian_id}
          surFermeture={fermer}
        />
      ) : null}
      {action?.type === "lien" ? (
        <DialogueLien lien={action.lien} surFermeture={fermer} />
      ) : null}
      {action?.type === "inviter" ? (
        <DialogueInvitation
          chemin={`/guardians/${action.lien.guardian_id}/account`}
          nom={action.lien.person.display_name}
          emailPropose={action.lien.account.email ?? action.lien.email}
          description={DESCRIPTION_INVITATION_TUTEUR}
          surFermeture={fermer}
        />
      ) : null}
    </SectionPage>
  );
}
