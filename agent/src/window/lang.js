export const tr = (text, values) => (values ? text.replace(/\{(\w+)\}/g, (_, key) => values[key]) : text);
