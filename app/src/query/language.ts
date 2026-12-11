// CodeMirror 6 language support for the query/constraint grammar:
// the Lezer parser from query.grammar, syntax highlighting via `styleTags`
// (@lezer/highlight -> the default CodeMirror highlight theme), bracket
// matching and bracket close/completion data. The editor itself lives in
// CodeEditor.tsx; this module is the reusable language definition.
import {
  bracketMatching,
  foldInside,
  foldNodeProp,
  LRLanguage,
  syntaxHighlighting,
  HighlightStyle,
} from '@codemirror/language';
import { tags, styleTags } from '@lezer/highlight';
import { parser } from './parser';

const keywordNodes = ['p', 'ATE', 'CDE', 'NDE', 'NIE', 'PNS', 'via'];

export const queryLanguage = LRLanguage.define({
  name: 'query',
  parser: parser.configure({
    props: [
      styleTags({
        ...Object.fromEntries(keywordNodes.map((k) => [k, tags.keyword])),
        treat: tags.propertyName,
        control: tags.propertyName,
        level0: tags.propertyName,
        level: tags.propertyName,
        ref: tags.propertyName,
        Identifier: tags.variableName,
        Level: tags.number,
        Number: tags.number,
        Rel: tags.operator,
        AddOp: tags.operator,
        Sign: tags.operator,
        '(': tags.bracket,
        ')': tags.bracket,
        '{': tags.bracket,
        '}': tags.bracket,
        ';': tags.punctuation,
        ',': tags.punctuation,
        '|': tags.punctuation,
      }),
      foldNodeProp.add({
        'Group Prob CfTerm RtTerm': foldInside,
      }),
    ],
  }),
  languageData: {
    closeBrackets: { brackets: ['(', ')', '{', '}'] },
  },
});

/** Extra editor extensions shared by the query and constraint editors. */
export const queryLanguageExtensions = [
  queryLanguage,
  syntaxHighlighting(
    HighlightStyle.define([
      { tag: tags.keyword, class: 'tok-keyword' },
      { tag: tags.variableName, class: 'tok-variable' },
      { tag: tags.number, class: 'tok-number' },
      { tag: tags.operator, class: 'tok-operator' },
      { tag: tags.bracket, class: 'tok-bracket' },
      { tag: tags.punctuation, class: 'tok-punctuation' },
      { tag: tags.propertyName, class: 'tok-property' },
    ]),
  ),
  bracketMatching(),
];
