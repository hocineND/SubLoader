"""Build the offline concept index from Kaikki's German Wiktionary JSONL.gz."""
import collections
import gzip
import json
import sys
from pathlib import Path


def clean(word):
    value = ' '.join(word.lower().split())
    if 0 < len(value) <= 64 and len(value.split()) <= 4 and all(c.isalpha() or c in " -'" or '\u064b' <= c <= '\u065f' for c in value):
        return value
    return ''


def concepts(entry):
    if entry['lang_code'] != 'de':
        return
    word = clean(entry['word'])
    if not word:
        return
    senses = collections.defaultdict(lambda: collections.defaultdict(set))
    for tr in entry.get('translations', []):
        lang = tr.get('lang_code')
        term = clean(tr.get('word', ''))
        if term and lang in ('ar', 'en'):
            senses[tr.get('sense_index', '')][lang].add(term)
    for idx, langs in senses.items():
        if not langs['ar']:
            continue
        terms = {word} | langs['ar'] | langs['en']
        for syn in entry.get('synonyms', []):
            if syn.get('sense_index', '') == idx:
                terms.add(clean(syn.get('word', '')))
        for form in entry.get('forms', []):
            val = clean(form.get('form', ''))
            if ' ' not in val:
                terms.add(val)
        terms.discard('')
        if len(terms) > 1:
            yield '\t'.join(sorted(terms))


with gzip.open(sys.argv[1]) as src:
    rows = sorted({row for line in src if b'"translations":' in line for row in concepts(json.loads(line))})
print(len(rows), 'senses')
header = """// German Wiktionary contributors via Kaikki (2026-12-01), CC BY-SA 4.0.
// https://de.wiktionary.org/ · https://kaikki.org/dewiktionary/rawdata.html
// https://creativecommons.org/licenses/by-sa/4.0/
// Filtered, grouped by sense and normalized by scripts/build_dictionary.py.
export const translations = `
"""
Path(sys.argv[2]).write_bytes((header + '\n'.join(rows) + '\n`;\n').encode())
