#!/usr/bin/env perl
# Turns the user guide, or the scene format it leads to, into one web page that the installer puts beside
# octant.exe: the pictures are inside it, so it opens in any browser, offline.
# Prints to standard output. It knows the Markdown the guide uses (headings,
# paragraphs, lists, tables, code blocks, pictures, links to other documents, bold, code) and fails on
# what it does not know, and on a picture it cannot read.
#
#   perl tools/installer/guide.pl docs/GUIDE.md
#
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
use strict;
use warnings;
use File::Basename qw(dirname);
use MIME::Base64 qw(encode_base64);

my $path = shift or die "usage: guide.pl <guide.md>\n";

sub slurp {
    my ($file) = @_;
    open my $in, '<:raw', $file or die "$file: $!\n";
    local $/;
    return scalar <$in>;
}

# The marks inside a line.
sub inline {
    my ($text) = @_;
    $text =~ s/&/&amp;/g;
    $text =~ s/</&lt;/g;
    $text =~ s/>/&gt;/g;
    $text =~ s{`([^`]+)`}{<code>$1</code>}g;
    # A link to another document goes to the page made of it.
    $text =~ s{\[([^\]]+)\]\((?:[\w./-]*/)?([\w-]+)\.md(#[\w-]+)?\)}{q(<a href=") . lc($2) . ".html" . ($3 // "") . qq(">$1</a>)}ge;
    # One to an example file, which is not installed, keeps its words only.
    $text =~ s{\[([^\]]+)\]\([\w./-]+\.toml\)}{$1}g;
    die "guide.pl does not know this link: $text\n" if $text =~ m{\]\(};
    $text =~ s{\*\*([^*]+)\*\*}{<b>$1</b>}g;
    return $text;
}

sub picture {
    my ($words, $file) = @_;
    my $data = encode_base64(slurp(dirname($path) . "/$file"), '');
    return qq{<img alt="} . inline($words) . qq{" src="data:image/png;base64,$data">\n};
}

sub table {
    my ($head, undef, @rows) = map { s/^\|\s*|\s*\|$//gr } split /\n/, shift;
    my $row = sub {
        my ($tag, $line) = @_;
        return '<tr>' . join('', map { "<$tag>" . inline($_) . "</$tag>" } split /\s*\|\s*/, $line) . "</tr>\n";
    };
    return "<table>\n" . $row->('th', $head) . join('', map { $row->('td', $_) } @rows) . "</table>\n";
}

sub list {
    my @items = split /^- /m, shift;
    shift @items;
    return "<ul>\n" . join('', map { s/\s+/ /g; s/ $//; '<li>' . inline($_) . "</li>\n" } @items) . "</ul>\n";
}

my $guide = slurp($path);
$guide =~ s/\r\n/\n/g;
my ($title) = $guide =~ /^# (.+)$/m or die "$path has no title\n";

my $body = '';
# A block ends at an empty line, except in code.
for my $block ($guide =~ /\G\n*(```.*?\n```(?=\n|\z)|.+?(?=\n\n|\z))/gs) {
    $block =~ s/\s+\z//;
    if ($block =~ /^(#+) (.+)$/) {
        $body .= '<h' . length($1) . '>' . inline($2) . '</h' . length($1) . ">\n";
    } elsif ($block =~ /^!\[(.*?)\]\((.*?)\)$/s) {
        $body .= picture($1, $2);
    } elsif ($block =~ /^```\w*\n(.*)\n```$/s) {
        $body .= '<pre>' . inline($1) . "</pre>\n";
    } elsif ($block =~ /^\|/) {
        $body .= table($block);
    } elsif ($block =~ /^- /) {
        $body .= list($block);
    } elsif ($block =~ /\S/) {
        die "guide.pl does not know this:\n$block\n" if $block =~ /^(?:\d+\. |> |\s{4}|```)/m;
        $body .= '<p>' . inline($block) . "</p>\n";
    }
}

binmode STDOUT;
print <<"PAGE";
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>@{[ inline($title) ]}</title>
<style>
:root { color-scheme: light dark; --text: #0a0b0b; --soft: #585e5b; --line: #dcdfdd; --back: #ffffff; --raised: #f4f5f4; }
\@media (prefers-color-scheme: dark) { :root { --text: #f1f3f2; --soft: #a4aaa7; --line: #343837; --back: #101212; --raised: #1b1d1d; } }
body { max-width: 46rem; margin: 3rem auto; padding: 0 1.25rem; background: var(--back); color: var(--text); font: 16px/1.6 Inter, "Segoe UI", sans-serif; }
h1 { font-size: 2rem; line-height: 1.2; font-weight: 600; }
h2 { font-size: 1.3rem; margin-top: 2.5rem; padding-top: 1.25rem; border-top: 1px solid var(--line); font-weight: 600; }
img { display: block; width: 100%; margin: 1.5rem 0; border: 1px solid var(--line); }
table { width: 100%; border-collapse: collapse; margin: 1.25rem 0; }
th, td { text-align: left; vertical-align: top; padding: .5rem .75rem .5rem 0; border-bottom: 1px solid var(--line); }
th { color: var(--soft); font-weight: 500; }
code, pre { font: 14px/1.5 "JetBrains Mono", Consolas, monospace; background: var(--raised); }
code { padding: .1rem .3rem; }
pre { padding: .9rem 1rem; overflow-x: auto; }
</style>
</head>
<body>
$body</body>
</html>
PAGE
