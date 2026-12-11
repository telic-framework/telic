import http from "node:http";

function readStdin(): Promise<Buffer> {
  return new Promise((resolve, reject) => {
    const chunks: Buffer[] = [];
    process.stdin.on("data", (chunk: Buffer | string) => {
      chunks.push(typeof chunk === "string" ? Buffer.from(chunk, "utf8") : chunk);
    });
    process.stdin.on("end", () => resolve(Buffer.concat(chunks)));
    process.stdin.on("error", reject);
  });
}

function postBridge(
  port: number,
  token: string,
  body: Buffer,
): Promise<{ status: number; body: Buffer }> {
  return new Promise((resolve, reject) => {
    const req = http.request(
      {
        hostname: "127.0.0.1",
        port,
        path: "/rpc",
        method: "POST",
        headers: {
          "content-type": "application/json",
          "content-length": String(body.length),
          "x-telic-bridge-token": token,
        },
      },
      (res) => {
        const chunks: Buffer[] = [];
        res.on("data", (chunk: Buffer | string) => {
          chunks.push(typeof chunk === "string" ? Buffer.from(chunk, "utf8") : chunk);
        });
        res.on("end", () => {
          resolve({
            status: res.statusCode ?? 500,
            body: Buffer.concat(chunks),
          });
        });
      },
    );
    req.on("error", reject);
    req.write(body);
    req.end();
  });
}

async function main(): Promise<void> {
  const portRaw = process.env.TELIC_LOCAL_BRIDGE_PORT;
  const token = process.env.TELIC_LOCAL_BRIDGE_TOKEN;
  if (!portRaw || !token) {
    process.stderr.write("missing TELIC_LOCAL_BRIDGE_PORT or TELIC_LOCAL_BRIDGE_TOKEN\n");
    process.exit(2);
  }
  const port = Number.parseInt(portRaw, 10);
  if (!Number.isInteger(port) || port <= 0 || port > 65535) {
    process.stderr.write(`invalid TELIC_LOCAL_BRIDGE_PORT: ${portRaw}\n`);
    process.exit(2);
  }
  const input = await readStdin();
  const response = await postBridge(port, token, input);
  if (response.status !== 200) {
    process.stderr.write(
      `local bridge returned HTTP ${response.status}: ${response.body.toString("utf8")}\n`,
    );
    process.exit(2);
  }
  process.stdout.write(response.body);
}

main().catch((error: unknown) => {
  const msg = error instanceof Error ? error.message : String(error);
  process.stderr.write(`${msg}\n`);
  process.exit(2);
});
