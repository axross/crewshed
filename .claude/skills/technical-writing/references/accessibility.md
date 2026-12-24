# Accessibility

Accessible documents convey meaning through more than one channel so the content survives screen readers and color-blind readers. Several accessibility wins are downstream consequences of other rules — descriptive link text and declared code-block languages help everyone.

**Guidelines:**

- MUST provide alt text for every non-decorative image; the alt text SHOULD describe the information the image conveys, not the image's appearance.
- MUST NOT rely on color alone to convey meaning (red text, green badges); pair color with a label, icon, or text marker so the meaning survives screen readers and color-blind readers.
- SHOULD use descriptive link text (covered in [doc-links.md](./doc-links.md), for writing link text) — accessibility is a downstream consequence of the same rule.
- MUST follow a strict heading hierarchy without skipped levels; screen readers use the hierarchy as the document outline.
- SHOULD declare the language for syntax highlighting in code blocks. See [code.md](./code.md#code-fence-language) when writing one.
