// Standalone server for any Node host (a VPS, a home PC, Render, Fly.io):
//   PORT=8080 node server.js
import { createServer } from "node:http";
import { defaultRoutes, serve } from "./lib/http.js";

const OPERATIONS = { "/api/register": "register", "/api/wake": "wake" };

const routes = defaultRoutes();
const port = Number(process.env.PORT ?? 8080);

createServer((req, res) => {
  const operation = OPERATIONS[new URL(req.url, "http://relay").pathname];
  if (!operation) {
    res.statusCode = 404;
    res.end();
    return;
  }
  serve(req, res, operation, routes);
}).listen(port, () => {
  console.log(`Ghost Talk push relay listening on port ${port}`);
});
