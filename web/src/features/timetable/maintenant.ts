"use client";

import * as React from "react";
import { jourActuel, minutesActuelles, type Instant } from "./semaine";

const lire = (): Instant => ({
  jour: jourActuel(),
  minutes: minutesActuelles(),
});

/** Jour et heure de Kinshasa, relus deux fois par minute. */
export function useMaintenant(): Instant {
  const [instant, setInstant] = React.useState(lire);
  React.useEffect(() => {
    const suivi = window.setInterval(() => {
      const suivant = lire();
      setInstant((avant) =>
        avant.jour === suivant.jour && avant.minutes === suivant.minutes
          ? avant
          : suivant,
      );
    }, 30_000);
    return () => window.clearInterval(suivi);
  }, []);
  return instant;
}
