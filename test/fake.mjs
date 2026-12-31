/** A stand-in for the AI companies: answers like Anthropic's and OpenAI's servers do. */
import { createServer } from 'node:http';

/**
 * @param {(q: {system: string, text: string, images: number, schema?: object, model: string, body: object, style: string}) => string | {status: number, message: string} | {stop: string, text?: string}} reply
 */
export async function fakeAI(reply) {
  const seen = [];
  const server = createServer(async (req, res) => {
    let raw = '';
    for await (const d of req) raw += d;
    const body = JSON.parse(raw || '{}');
    const claude = req.url.startsWith('/v1/messages');
    const parts = claude ? body.messages[0].content : body.messages[1].content;
    const list = Array.isArray(parts) ? parts : [{ type: 'text', text: parts }];
    const q = {
      style: claude ? 'claude' : 'openai', model: body.model, body, headers: req.headers, url: req.url,
      system: claude ? body.system[0].text : body.messages[0].content, text: list.filter((x) => x.type === 'text').map((x) => x.text).join(''), images: list.filter((x) => x.type !== 'text').length,
      schema: claude ? body.output_config?.format?.schema : body.response_format?.json_schema.schema,
    };
    seen.push(q);
    let a;
    try { a = await reply(q); } catch (e) { a = { status: 400, type: 'invalid_request_error', message: e.message }; }
    if (a === null) return;
    if (a.status) { res.writeHead(a.status, { 'content-type': 'application/json' }); res.end(JSON.stringify(claude ? { type: 'error', error: { type: a.type || 'api_error', message: a.message } } : { error: { message: a.message } })); return; }
    const text = typeof a === 'string' ? a : a.text || '';
    if (!claude) { res.writeHead(200, { 'content-type': 'application/json' }); res.end(JSON.stringify({ choices: [{ message: { content: text } }], usage: { prompt_tokens: 120, completion_tokens: 7, prompt_tokens_details: { cached_tokens: 20 } } })); return; }
    res.writeHead(200, { 'content-type': 'text/event-stream' });
    const send = (type, data) => res.write(`event: ${type}\ndata: ${JSON.stringify({ type, ...data })}\n\n`);
    send('message_start', { message: { id: 'msg_1', type: 'message', role: 'assistant', model: body.model, content: [], stop_reason: null, stop_sequence: null, usage: { input_tokens: 100, cache_read_input_tokens: 50, cache_creation_input_tokens: 0, output_tokens: 1 } } });
    send('content_block_start', { index: 0, content_block: { type: 'text', text: '' } });
    for (const piece of text.match(/[\s\S]{1,9}/g) || []) send('content_block_delta', { index: 0, delta: { type: 'text_delta', text: piece } });
    send('content_block_stop', { index: 0 });
    send('message_delta', { delta: { stop_reason: a.stop || 'end_turn', stop_sequence: null }, usage: { output_tokens: 9 } });
    send('message_stop', {});
    res.end();
  });
  await new Promise((ok) => { server.listen(0, '127.0.0.1', ok); });
  return { url: `http://127.0.0.1:${server.address().port}`, seen, close: () => new Promise((ok) => { server.closeAllConnections?.(); server.close(ok); }) };
}

/** Turns `<Name>` in a line into the number that the control has in the notes. */
export const numbers = (line, text) => line.replace(/<([^>]+)>/g, (_, name) => {
  const m = new RegExp(`\\[(\\d+)\\][^\\[\\n]*${name}`).exec(text.slice(Math.max(0, text.lastIndexOf('\nPAGE:'))));
  if (!m) throw new Error(`"${name}" is not in the notes:\n${text}`);
  return m[1];
});
