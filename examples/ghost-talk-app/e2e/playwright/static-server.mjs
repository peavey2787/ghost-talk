// Serves the built web app for E2E. Node's listen backlog (511) absorbs two
// instances loading every asset at once; Python's http.server queues only 5
// and refuses the rest on Windows, leaving an instance without its wasm.
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

const [root, port] = [path.resolve(process.argv[2]), Number(process.argv[3])];
const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.wasm': 'application/wasm',
  '.json': 'application/json',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.ico': 'image/x-icon',
  '.webmanifest': 'application/manifest+json',
};

function resolve(url) {
  const relative = decodeURIComponent(new URL(url, 'http://localhost').pathname);
  const file = path.join(root, relative.endsWith('/') ? `${relative}index.html` : relative);
  return file.startsWith(root) ? file : null;
}

http
  .createServer((request, response) => {
    const file = resolve(request.url);
    fs.stat(file ?? '', (error, stats) => {
      if (error || !stats.isFile()) {
        response.writeHead(404).end();
        return;
      }
      const type = TYPES[path.extname(file).toLowerCase()] ?? 'application/octet-stream';
      response.writeHead(200, { 'Content-Type': type, 'Content-Length': stats.size });
      fs.createReadStream(file).pipe(response);
    });
  })
  .listen(port, '127.0.0.1');
