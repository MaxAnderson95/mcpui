// A local MCP server for trying the workbench without an account.
import { createInterface } from "node:readline";

const tools = [
  {
    name: "convert_temperature",
    description: "Convert a temperature between Celsius and Fahrenheit. Returns the converted value and its unit.",
    annotations: { readOnlyHint: true },
    inputSchema: {
      type: "object",
      required: ["value", "unit"],
      properties: {
        value: { type: "number", description: "Temperature to convert.", default: 21 },
        unit: { type: "string", description: "Unit of the input temperature.", enum: ["C", "F"], default: "C" }
      }
    }
  },
  {
    name: "echo",
    description: "Inspect a round trip with text and nested JSON.",
    inputSchema: { type: "object", properties: {
      message: { type: "string", default: "Hello from mcpui" },
      metadata: { type: "object", default: { source: "lab" } }
    }}
  },
  {
    name: "slow_response",
    description: "Wait five seconds before returning a result. Try stopping the request.",
    inputSchema: { type: "object", properties: {} }
  },
  {
    name: "return_error",
    description: "Return a tool error to test the inspector.",
    inputSchema: { type: "object", properties: {} }
  }
];

const text = text => ({ type: "text", text });
const fail = message => ({ isError: true, content: [text(message)] });
async function respond(method, params) {
  switch (method) {
    case "initialize": return {
      protocolVersion: "2025-11-25",
      serverInfo: { name: "mcpui lab", version: "1.0.0" },
      capabilities: { tools: {}, prompts: {}, resources: {}, completions: {} }
    };
    case "ping": return {};
    case "tools/list": return { tools };
    case "tools/call": {
      const { name, arguments: args } = params;
      let output;
      if (name === "convert_temperature") {
        if (typeof args.value !== "number" || !["C", "F"].includes(args.unit))
          return fail("Provide a numeric value and a unit of C or F.");
        const c = args.unit === "C";
        output = { value: +(c ? args.value * 1.8 + 32 : (args.value - 32) / 1.8).toFixed(2), unit: c ? "F" : "C" };
      } else if (name === "echo") output = args;
      else if (name === "slow_response") {
        await new Promise(resolve => setTimeout(resolve, 5000));
        output = { elapsedSeconds: 5 };
      } else return fail("This is a deliberate tool error. Inspect the JSON for isError.");
      return { content: [text(JSON.stringify(output))], structuredContent: output };
    }
    case "prompts/list": return { prompts: [{ name: "greet", description: "Compose a greeting.", arguments: [{ name: "name", required: true }] }] };
    case "prompts/get": return { messages: [{ role: "user", content: text("Hello, " + params.arguments.name + "!") }] };
    case "resources/list": return { resources: [{ uri: "lab://notes/start", name: "Getting started", mimeType: "text/plain" }] };
    case "resources/templates/list": return { resourceTemplates: [{ uriTemplate: "lab://notes/{topic}", name: "Notes by topic" }] };
    case "resources/read": return { contents: [{ uri: params.uri, text: "Topic: " + params.uri.split("/").pop() + "\nTry the echo tool or the greet prompt." }] };
    case "completion/complete": return { completion: { values: ["Ada", "Alex", "Sam"].filter(v => v.startsWith(params.argument.value)) } };
    default: return null;
  }
}

createInterface({ input: process.stdin }).on("line", async line => {
  const { id, method, params } = JSON.parse(line);
  if (id === undefined) return;
  const result = await respond(method, params);
  const error = { code: -32601, message: "Method not found" };
  console.log(JSON.stringify({ jsonrpc: "2.0", id, ...(result ? { result } : { error }) }));
});
