"use client";

import * as React from "react";
import { MailX, Search, Send } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { FormField } from "@/components/patterns/form-field";
import { MenuActions } from "@/components/patterns/menu-actions";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { momentEnPhrase } from "@/features/compte/moments";
import { Pagination } from "@/features/compte/pagination";
import { PorteeNommee } from "@/features/roles/cibles";
import { useConfirmationRole } from "@/features/roles/confirmation";
import { IdentiteUtilisateur } from "@/features/utilisateurs/identite-utilisateur";
import { messageErreurInvitation } from "@/features/utilisateurs/messages-utilisateurs";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import {
  ROUTE_BFF_INVITATIONS,
  annulerInvitation,
  renvoyerInvitation,
  type InvitationEnAttente,
  type RolePromis,
} from "@/lib/api/utilisateurs";
import { usePermissions } from "@/lib/session/session";

/**
 * Invitations sans réponse (US-03-05, UX-IAM-02) : elles se cherchent, se renvoient à la
 * bonne adresse et s'annulent. Une invitation expirée reste là : c'est elle qu'on vient
 * renvoyer. Aucun jeton ne s'affiche.
 */

const PAR_PAGE = 20;
const DELAI_RECHERCHE_MS = 300;

function RolesPromis({ roles }: { roles: RolePromis[] }) {
  return roles.map(({ role_code, role_name, scopes }) => (
    <span key={role_code} className="font-medium text-texte-1">
      {role_name ?? role_code}
      {scopes.length > 0 ? (
        <span className="font-normal text-texte-2">
          {" "}
          (<PorteeNommee scopes={scopes} />)
        </span>
      ) : null}
    </span>
  ));
}

function DialogueRenvoi({
  invitation,
  surFermeture,
  surEnvoi,
}: {
  invitation: InvitationEnAttente;
  surFermeture: () => void;
  surEnvoi: (message: { ton: "succes" | "attention"; texte: string }) => void;
}) {
  const [email, setEmail] = React.useState(invitation.email);
  const [erreur, setErreur] = React.useState<string>();
  const [envoi, setEnvoi] = React.useState(false);
  const { confirmer, dialogue } = useConfirmationRole("user.invite");
  const adresse = email.trim();

  async function renvoyer(evenement: React.FormEvent) {
    evenement.preventDefault();
    if (envoi) return;
    if (adresse === "") {
      setErreur("L'adresse e-mail est obligatoire.");
      return;
    }
    setEnvoi(true);
    setErreur(undefined);
    const resultat = await confirmer(() =>
      renvoyerInvitation(invitation.id, { email: adresse }),
    );
    setEnvoi(false);
    if (!resultat.ok) {
      setErreur(messageErreurInvitation(resultat.code, resultat.details));
      return;
    }
    surEnvoi(
      resultat.emailSent
        ? { ton: "succes", texte: `Invitation renvoyée à ${adresse}.` }
        : {
            ton: "attention",
            texte: `L'invitation de ${adresse} est prête, mais le message n'est pas parti. Renvoyez-la dans quelques minutes.`,
          },
    );
  }

  return (
    <Dialog
      open
      onOpenChange={(ouvert) => {
        if (!ouvert && !envoi) surFermeture();
      }}
    >
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Renvoyer l&apos;invitation</DialogTitle>
          <DialogDescription>
            Un nouveau lien part à cette adresse. Le précédent ne sert plus.
          </DialogDescription>
        </DialogHeader>
        <form
          noValidate
          onSubmit={(evenement) => {
            void renvoyer(evenement);
          }}
          className="flex flex-col gap-4"
        >
          <FormField
            id="renvoi-email"
            label="Adresse e-mail"
            required
            error={erreur}
            help="Corrigez-la si elle était fausse."
          >
            <Input
              type="email"
              value={email}
              autoComplete="off"
              onChange={(evenement) => {
                setEmail(evenement.target.value);
                setErreur(undefined);
              }}
            />
          </FormField>
          <DialogFooter>
            <Button
              type="button"
              variant="secondary"
              disabled={envoi}
              onClick={surFermeture}
            >
              Annuler
            </Button>
            <Button type="submit" loading={envoi} loadingText="Envoi…">
              Renvoyer
            </Button>
          </DialogFooter>
        </form>
        {dialogue}
      </DialogContent>
    </Dialog>
  );
}

export function Invitations() {
  const { peut } = usePermissions();
  const [texte, setTexte] = React.useState("");
  const [recherche, setRecherche] = React.useState("");
  const [page, setPage] = React.useState(1);
  const [aRenvoyer, setARenvoyer] = React.useState<InvitationEnAttente | null>(
    null,
  );
  const [aAnnuler, setAAnnuler] = React.useState<InvitationEnAttente | null>(
    null,
  );
  const [enAction, setEnAction] = React.useState(false);
  const [erreur, setErreur] = React.useState<string>();
  const [message, setMessage] = React.useState<{
    ton: "succes" | "attention";
    texte: string;
  } | null>(null);

  React.useEffect(() => {
    if (texte.trim() === recherche) return;
    const minuterie = setTimeout(() => {
      setRecherche(texte.trim());
      setPage(1);
    }, DELAI_RECHERCHE_MS);
    return () => clearTimeout(minuterie);
  }, [recherche, texte]);

  const lecture = useLecture<PageApi<InvitationEnAttente>>(
    ROUTE_BFF_INVITATIONS,
    {
      parametres: {
        page,
        page_size: PAR_PAGE,
        q: recherche || undefined,
      },
      garderPrecedent: true,
    },
  );

  async function annuler(invitation: InvitationEnAttente) {
    if (enAction) return;
    setEnAction(true);
    setErreur(undefined);
    const resultat = await annulerInvitation(invitation.id);
    setEnAction(false);
    if (!resultat.ok) {
      setErreur(messageErreurInvitation(resultat.code));
      return;
    }
    setAAnnuler(null);
    setMessage({
      ton: "succes",
      texte: `Invitation de ${invitation.email} annulée.`,
    });
    void lecture.refetch();
  }

  const total = lecture.data?.total;
  // Une recherche sans résultat garde son champ ; sans invitation, rien à chercher.
  const cherchable = recherche !== "" || (total ?? 0) > 5;
  return (
    <section
      aria-labelledby="invitations-en-attente-titre"
      className="flex flex-col gap-3"
    >
      <h2
        id="invitations-en-attente-titre"
        className="text-title font-semibold"
      >
        Invitations en attente{total === undefined ? "" : ` (${total})`}
      </h2>
      {message ? <Alerte ton={message.ton} titre={message.texte} /> : null}
      {cherchable ? (
        <div className="relative">
          <Input
            type="search"
            aria-label="Rechercher une invitation"
            placeholder="Nom ou e-mail…"
            value={texte}
            onChange={(evenement) => setTexte(evenement.target.value)}
            className="pr-10"
          />
          <Search
            aria-hidden="true"
            strokeWidth={1.75}
            className="pointer-events-none absolute top-1/2 right-3.5 size-4.5 -translate-y-1/2 text-texte-3"
          />
        </div>
      ) : null}
      <EtatLecture
        lecture={lecture}
        titreErreur="Les invitations n'ont pas pu être chargées."
        chargement={<SkeletonTable rows={3} columns={1} />}
        estVide={(donnees) => donnees.total === 0}
        vide={
          recherche ? (
            <p className="text-small text-texte-2">
              Aucune invitation ne correspond à « {recherche} ».
            </p>
          ) : (
            <div className="flex flex-col gap-1 text-small">
              <p className="font-semibold">Aucune invitation en attente</p>
              <p className="text-texte-2">
                Toutes ont été acceptées ou annulées.
              </p>
            </div>
          )
        }
      >
        {({ items, total: nombre }) => (
          <>
            <ul className="flex flex-col gap-4">
              {items.map((invitation) => (
                <li
                  key={invitation.id}
                  className="flex items-start justify-between gap-2 text-small"
                >
                  <IdentiteUtilisateur
                    email={invitation.email}
                    nom={invitation.person_name}
                    attendue
                  >
                    <span className="flex flex-wrap gap-x-1.5 text-caption font-normal text-texte-2">
                      <RolesPromis
                        roles={
                          invitation.roles ?? [
                            {
                              role_code: invitation.role_code,
                              role_name: invitation.role_name,
                              scopes: [],
                            },
                          ]
                        }
                      />
                      {invitation.expired ? (
                        <span className="font-semibold text-danger">
                          · expirée {momentEnPhrase(invitation.expires_at)}
                        </span>
                      ) : (
                        <span>
                          · expire {momentEnPhrase(invitation.expires_at)}
                        </span>
                      )}
                    </span>
                  </IdentiteUtilisateur>
                  {invitation.manageable && peut("user.create") ? (
                    <MenuActions
                      libelle={`Actions pour ${invitation.person_name ?? invitation.email}`}
                      actions={[
                        {
                          libelle: "Renvoyer ou corriger l'adresse",
                          icone: Send,
                          surChoix: () => {
                            setMessage(null);
                            setARenvoyer(invitation);
                          },
                        },
                        {
                          libelle: "Annuler l'invitation",
                          icone: MailX,
                          destructive: true,
                          surChoix: () => {
                            setMessage(null);
                            setErreur(undefined);
                            setAAnnuler(invitation);
                          },
                        },
                      ]}
                    />
                  ) : null}
                </li>
              ))}
            </ul>
            <Pagination
              libelle="Pagination des invitations"
              page={page}
              pages={Math.ceil(nombre / PAR_PAGE)}
              surPage={setPage}
            />
          </>
        )}
      </EtatLecture>
      <p className="text-caption text-texte-2">
        Le lien d&apos;activation est transmis uniquement par e-mail : aucun
        jeton n&apos;est affiché ici.
      </p>

      {aRenvoyer ? (
        <DialogueRenvoi
          key={aRenvoyer.id}
          invitation={aRenvoyer}
          surFermeture={() => setARenvoyer(null)}
          surEnvoi={(retour) => {
            setARenvoyer(null);
            setMessage(retour);
            void lecture.refetch();
          }}
        />
      ) : null}
      <ConfirmDialog
        open={aAnnuler !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) setAAnnuler(null);
        }}
        title="Annuler cette invitation"
        description={
          <p>
            Le lien envoyé à{" "}
            <span className="font-medium">{aAnnuler?.email}</span>{" "}
            n&apos;ouvrira plus rien. Vous pourrez inviter cette personne à
            nouveau.
          </p>
        }
        confirmLabel="Annuler l'invitation"
        cancelLabel="Garder l'invitation"
        loadingLabel="Annulation…"
        variant="destructive"
        loading={enAction}
        error={erreur}
        onConfirm={() => {
          if (aAnnuler) void annuler(aAnnuler);
        }}
      />
    </section>
  );
}
