/*
 * Façade HTTPS du site d'essai. Safari ne garde pas un cookie `Secure` reçu sur
 * http://localhost : sans elle, personne ne s'y connecterait. Chrome et Firefox
 * n'en ont pas besoin.
 *
 *   node tls.mjs <port> <port du site> <certificat> <clé>
 */
import { readFileSync } from "node:fs";
import { request } from "node:http";
import { createServer } from "node:https";

const [port, portSite, certificat, cle] = process.argv.slice(2);

createServer({ cert: readFileSync(certificat), key: readFileSync(cle) }, (requete, reponse) => {
  const amont = request(
    {
      host: "localhost",
      port: portSite,
      method: requete.method,
      path: requete.url,
      headers: { ...requete.headers, "x-forwarded-proto": "https" },
    },
    (recue) => {
      reponse.writeHead(recue.statusCode ?? 502, recue.headers);
      recue.pipe(reponse);
    },
  );
  amont.on("error", () => {
    if (!reponse.headersSent) reponse.writeHead(502);
    reponse.end();
  });
  requete.pipe(amont);
}).listen(Number(port), "localhost");
