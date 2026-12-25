import type { Metadata } from "next";
import { CorpsPage } from "@/components/patterns/page";
import { SessionsAppareils } from "@/features/compte/sessions-appareils";

/* Sessions et appareils (US-02-06, FR-AUTH-003, FR-IAM-013, UX-AUTH-08) :
 * l'utilisateur consulte ses sessions actives et révoque un accès qu'il ne
 * reconnaît pas. Seules les sessions de l'utilisateur connecté sont listées. */

export const metadata: Metadata = {
  title: "Sessions et appareils",
  description:
    "Consultez les appareils connectés à votre compte et révoquez un accès que vous ne reconnaissez pas.",
};

export default function SessionsPage() {
  return (
    <CorpsPage largeur="fiche">
      <SessionsAppareils />
    </CorpsPage>
  );
}
