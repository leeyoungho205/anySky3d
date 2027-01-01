// 개발용 서버: http://localhost:8080
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';
const file = new URL('../index.html', import.meta.url);
const port = Number(process.env.PORT ?? 8080);
createServer((_, res) => {
  res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' });
  res.end(readFileSync(file));
}).listen(port, () => console.log(`http://localhost:${port}`));
