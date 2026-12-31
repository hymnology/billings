\version "2.24.0"
#(set-default-paper-size "a4")
#(set-global-staff-size 16)

\header {
  title = "Alleluia"
  poet = "John Newton (1725–1807)"
  meter = "ALLELUIA  4"
  tagline = ##f
}

global = {
  \key c \major
  \time 4/4
  \set Score.autoBeaming = ##f
  \set Score.forbidBreakBetweenBarLines = ##f
  \override Score.NonMusicalPaperColumn.line-break-permission = ##f
}

soprano = {
    c'4 d'4 e'4 g'4( f'4)
    \bar "|."
}

verseA = \lyricmode { Al -- le -- lu -- ia __ _ }

\score {
  \new ChoirStaff <<
    \new Staff \with { \consists Merge_rests_engraver } <<
      \global
      \new Voice = "soprano" { \soprano }
    >>
    \new Lyrics \with { ignoreMelismata = ##t } \lyricsto "soprano" \verseA
  >>
  \layout {
    indent = 0
    \context { \Lyrics \override LyricSpace.minimum-distance = #1.0 }
  }
}
