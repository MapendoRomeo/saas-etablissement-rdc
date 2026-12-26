import { Suspense, type ReactNode } from "react";
import { Coque } from "@/components/shell/coque";
import { SqueletteCoque } from "@/components/shell/squelette-coque";

/* Écrans connectés. La frontière `Suspense` couvre les lectures d'URL de la
 * coque (`usePathname`, `useSearchParams`), inconnues au prérendu. */
export default function DispositionApplication({
  children,
}: {
  children: ReactNode;
}) {
  return (
    <Suspense fallback={<SqueletteCoque />}>
      <Coque>{children}</Coque>
    </Suspense>
  );
}
