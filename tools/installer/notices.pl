#!/usr/bin/env perl
# Writes the licenses of everything built into octant.exe: the crates it links
# (from `cargo metadata`, read on standard input) with the license files they
# come with, the fonts and icons in app/assets and the pictures of the Earth. Prints to standard output.
# Fails when a crate names no license.
#
#   cargo metadata --format-version 1 --locked --filter-platform <target> | perl notices.pl <repository>
#
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
use strict;
use warnings;
use JSON::PP;

my $root = shift or die "usage: notices.pl <repository>\n";
local $/;
binmode STDOUT;
my $metadata = JSON::PP->new->utf8->decode(<STDIN>);
my %package = map { $_->{id} => $_ } @{ $metadata->{packages} };
my %node = map { $_->{id} => $_ } @{ $metadata->{resolve}{nodes} };

sub slurp {
    my ($path) = @_;
    open my $file, '<:raw', $path or die "$path: $!\n";
    my $text = <$file>;
    $text =~ s/\r\n/\n/g;
    $text =~ s/\s+\z/\n/;
    return $text;
}

# What the app links: normal dependencies, not those of builds or tests.
my ($app) = grep { $package{$_}{name} eq 'octant' } keys %package;
my %linked;
my @next = ($app);
while (defined(my $id = shift @next)) {
    next if $linked{$id}++;
    for my $dependency (@{ $node{$id}{deps} }) {
        push @next, $dependency->{pkg} if grep { !defined $_->{kind} } @{ $dependency->{dep_kinds} };
    }
}
my @crates = sort { $a->{name} cmp $b->{name} || $a->{version} cmp $b->{version} }
    grep { defined $_->{source} } map { $package{$_} } keys %linked;

print "Octant is built with the work of others. Their names and licenses follow.\n\n";
my (%text, @texts);
for my $crate (@crates) {
    my $license = $crate->{license} // ($crate->{license_file} ? "see its license file" : undef);
    die "$crate->{name} $crate->{version} names no license\n" unless defined $license;
    print "$crate->{name} $crate->{version}\n    $license\n";
    print "    $crate->{repository}\n" if $crate->{repository};
    (my $folder = $crate->{manifest_path}) =~ s{[/\\]Cargo\.toml\z}{};
    $folder =~ s{\\}{/}g;
    opendir my $listing, $folder or die "$folder: $!\n";
    for my $name (sort grep { /^(licen[cs]e|copying|notice|copyright|unlicense)/i && -f "$folder/$_" } readdir $listing) {
        my $text = slurp("$folder/$name");
        push @texts, $text unless $text{$text};
        push @{ $text{$text} }, "$crate->{name} $crate->{version}";
    }
}
for my $path (sort glob("\"$root/app/assets/fonts/*\" \"$root/app/assets/icons/*\"")) {
    my ($name) = $path =~ m{/([^/]*(?:LICENSE|OFL|NOTICE)[^/]*)\z}i or next;
    my $text = slurp($path);
    push @texts, $text unless $text{$text};
    push @{ $text{$text} }, $path =~ m{/fonts/} ? "the fonts ($name)" : "the icons ($name)";
}
{
    my $earth = "$root/scene/assets/earth/README.md";
    push @texts, slurp($earth);
    push @{ $text{ $texts[-1] } }, "the pictures of the Earth";
}
for my $text (@texts) {
    print "\n", '-' x 78, "\n", join(', ', @{ $text{$text} }), "\n", '-' x 78, "\n\n", $text;
}
