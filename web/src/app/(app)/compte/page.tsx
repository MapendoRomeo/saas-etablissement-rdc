import type { Metadata } from "next";
import { CorpsPage } from "@/components/patterns/page";
import { MonCompte } from "@/features/compte/mon-compte";

/* Mon compte (UX-AUTH-08) : le profil lu dans la session, ce que les rôles
 * ouvrent, et les appareils connectés, révocables d'ici. */

export const metadata: Metadata = {
  title: "Mon compte",
  description:
    "Consultez votre profil, ce que votre rôle vous ouvre et les appareils connectés à votre compte.",
};

export default function ComptePage() {
  return (
    <CorpsPage largeur="fiche">
      <MonCompte />
    </CorpsPage>
  );
}
