# Writes the two sample runs of a motor test that the user guide compares:
#   perl tools/samples/motor_runs.pl app/assets/samples
#
# The data is simulated, and the same on every run of this script. A motor is
# switched on, held at 24 V and switched off, twice: motor_run_a.csv with a good
# bearing, and motor_run_b.csv, which starts 1.2 s later, with a worn one: it
# turns slower, draws more current, vibrates more and gets warmer.
#
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
use strict;
use warnings;

my $folder = shift or die "usage: perl motor_runs.pl <folder>\n";
my $STEP = 0.01;    # seconds between samples
my $LENGTH = 30;    # seconds in a run

# A steady wobble in place of noise: no random numbers, so the files never change.
sub wobble {
    my ($n, $seed) = @_;
    return (sin($n * 1.7 + $seed) + sin($n * 4.3 + 2 * $seed) + sin($n * 9.1 + 3 * $seed)) / 3;
}

sub write_run {
    my ($file, $start, $friction) = @_;
    my ($speed, $warmth) = (0, 0);
    open my $out, '>:raw', "$folder/$file" or die "$folder/$file: $!\n";
    print $out "time_s,voltage [V],current [A],speed [rpm],temperature [C],vibration [g],mode,contactor\n";
    for my $n (0 .. $LENGTH / $STEP) {
        my $time = $n * $STEP;
        my $on = $time >= $start && $time < $start + 18;
        my $voltage = $on ? 24 : 0;
        my $goal = $voltage * 125 * (1 - 0.06 * $friction);
        $speed += ($goal - $speed) * $STEP / ($on ? 1.5 : 2.4 / (1 + 0.5 * $friction));
        my $current = $on ? 1.8 * (1 + 0.35 * $friction) + 9 * ($goal - $speed) / 3000 : 0;
        $warmth += ($current * $current * 0.11 - $warmth * 0.02) * $STEP;
        my $mode = $on ? ($speed < 0.95 * $goal ? 'SPIN_UP' : 'HOLD') : $speed > 30 ? 'COAST' : 'IDLE';
        printf $out "%.2f,%.3f,%.3f,%.1f,%.2f,%.4f,%s,%s\n",
            $time,
            $voltage + ($on ? 0.04 * wobble($n, 1) - 0.05 * $current : 0.01 * wobble($n, 1)),
            $current + 0.03 * wobble($n, 2),
            $speed + ($speed > 1 ? 4 * wobble($n, 3) : 0),
            22 + $warmth + 0.05 * wobble($n, 4),
            ($speed / 3000) * (0.08 + 0.17 * $friction) * wobble($n, 5) + 0.004 * wobble($n, 6),
            $mode,
            $on ? 'true' : 'false';
    }
    close $out or die "$folder/$file: $!\n";
}

write_run('motor_run_a.csv', 3.0, 0);
write_run('motor_run_b.csv', 4.2, 1);
