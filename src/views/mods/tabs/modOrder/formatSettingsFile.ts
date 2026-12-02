const jsonTokens = /"(?:\\.|[^"\\])*"|[{}[\],:]|[^{}[\],:"\s]+/g;

function prettyJson(tokens: string[]) {
  const lines: string[] = [];
  let depth = 0;
  let line = "";
  const finishLine = () => {
    lines.push("  ".repeat(Math.min(depth, 32)) + line);
    line = "";
  };
  for (const [index, token] of tokens.entries()) {
    if (token === "{" || token === "[") {
      line += token;
      if (tokens[index + 1] !== (token === "{" ? "}" : "]")) {
        finishLine();
        depth++;
      }
    } else if (token === "}" || token === "]") {
      if (tokens[index - 1] !== (token === "}" ? "{" : "[")) {
        finishLine();
        depth--;
      }
      line += token;
    } else if (token === ",") {
      line += ",";
      finishLine();
    } else {
      line += token === ":" ? ": " : token;
    }
  }
  finishLine();
  return lines.join("\n");
}

function restoreLineEndings(raw: string, draft: string) {
  const endings = raw.match(/\r\n|\r|\n/g) ?? [];
  const first = endings[0] ?? "\n";
  if (endings.every((ending) => ending === first))
    return draft.replaceAll("\n", first);
  const oldLines = raw.split(/\r\n|\r|\n/);
  const lines = draft.split("\n");
  let oldEnd = oldLines.length;
  let newEnd = lines.length;
  while (oldEnd && newEnd && oldLines[oldEnd - 1] === lines[newEnd - 1]) {
    oldEnd--;
    newEnd--;
  }
  return lines
    .map((line, i) => {
      if (i === lines.length - 1) return line;
      const source =
        i >= newEnd
          ? oldEnd + i - newEnd
          : Math.min(i, Math.max(0, oldEnd - 1));
      return line + (endings[source] ?? endings.at(-1));
    })
    .join("");
}

export function formatSettingsFile(file: string, original: string) {
  const bom = original.startsWith("\uFEFF") ? "\uFEFF" : "";
  const raw = original.slice(bom.length);
  const text = raw.replace(/\r\n?/g, "\n");
  const plain = {
    original,
    text,
    serialize: (draft: string) => bom + restoreLineEndings(raw, draft),
  };
  const body = raw.trim();
  if (!/\.json$/i.test(file) || !/^[{[]/.test(body) || /[\r\n]/.test(body))
    return plain;
  try {
    JSON.parse(raw);
  } catch {
    return plain;
  }
  const tokens = body.match(jsonTokens) ?? [];
  const start = raw.indexOf(body);
  return {
    original,
    text: prettyJson(tokens),
    serialize(draft: string) {
      JSON.parse(draft);
      const edited = draft.match(jsonTokens) ?? [];
      let index = 0;
      const compact =
        tokens.length === edited.length
          ? body.replace(jsonTokens, () => edited[index++])
          : edited.join("");
      return (
        bom + raw.slice(0, start) + compact + raw.slice(start + body.length)
      );
    },
  };
}
