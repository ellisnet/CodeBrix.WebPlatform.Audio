================================================================================
THE Ogg/Vorbis TEST FILES of codebrix-audio
================================================================================

WHAT THEY ARE AND THEIR LICENCE
-------------------------------
Every file in this folder was GENERATED for the CodeBrix.WebPlatform.Audio
repository: the sound is synthesised from formulas (sine tones, sweeps,
pseudo-random noise, clicks); no recording and no third-party material is in
any of them. They are the repository's own work and are covered by its
LICENSE (Apache License 2.0), like its source code. Anyone may reuse them under
that licence alone.

They were encoded with the Vorbis encoder already installed on the
development machine: ffmpeg's libvorbis encoder (the Debian packages ffmpeg
7.1.5 and libvorbisenc2 1.3.7). ffmpeg's lavfi sources (`sine`, `aevalsrc`)
made the sound; `-map_metadata -1 -fflags +bitexact -flags:a +bitexact` keep
the files free of dates and tool tags (the stream serial is 0 in every file).
Re-running the commands gives files that decode to the same sound; the bytes
can differ with another encoder version, so the tests check what the files
decode to (lengths in samples, frequencies, channel layout, and bit-for-bit
agreement with lewton's own reader), never the bytes of the files.

THE FILES
---------
Each command is run as:
    ffmpeg -hide_banner -loglevel error -y -f lavfi -i "<source>" \
        -map_metadata -1 -fflags +bitexact -flags:a +bitexact \
        -c:a libvorbis -q:a <quality> <file>

mono-44100-q4-sine440-2s.ogg (6927 bytes)
    source  sine=frequency=440:sample_rate=44100:duration=2
    quality 4. Mono, 44.1 kHz, 88200 samples.

mono-22050-q0-sine1000-1s.ogg (4326 bytes)
    source  sine=frequency=1000:sample_rate=22050:duration=1
    quality 0. Mono, 22.05 kHz, 22050 samples.

mono-48000-q4-short-960samples.ogg (3977 bytes)
    source  aevalsrc=0.5*sin(2*PI*880*t):s=48000:d=0.02
    quality 4. Mono, 48 kHz, 960 samples: the whole audio fits on one page
    (the very short case, and the end trimmed on the stream's only audio page).

mono-22050-q0-clicks-75s.ogg (114585 bytes)
    source  aevalsrc=0.15*sin(2*PI*330*t)+if(lt(mod(t\,0.5)\,0.012)\,0.8*sin(2*PI*2500*t)\,0):s=22050:d=75
    quality 0. Mono, 22.05 kHz, 1653750 samples (75 s): a quiet 330 Hz tone
    with a 12 ms 2500 Hz click every half second. The long file for the seek
    tests, and a beat track for the analysis tests.

stereo-48000-q6-left440-right660-3s.ogg (17349 bytes)
    source  aevalsrc=0.5*sin(2*PI*440*t)|0.5*sin(2*PI*660*t):s=48000:d=3
    quality 6. Stereo, 48 kHz, 144000 samples: 440 Hz on the left, 660 Hz on
    the right (the channel layout test).

stereo-32000-q10-sweeps-2s.ogg (14121 bytes)
    source  aevalsrc=0.4*sin(2*PI*(200*t+300*t*t))|0.4*sin(2*PI*(1800*t-300*t*t)):s=32000:d=2
    quality 10. Stereo, 32 kHz, 64000 samples: a rising and a falling sweep.

stereo-44100-q2-noise-1.5s.ogg (17849 bytes)
    source  aevalsrc=0.3*(2*random(0)-1)|0.3*(2*random(1)-1):s=44100:d=1.5
    quality 2. Stereo, 44.1 kHz, 66150 samples of pseudo-random white noise.

stereo-44100-q5-mix-30s.ogg (327192 bytes)
    source  aevalsrc=(0.2*sin(2*PI*261.63*t)+0.15*sin(2*PI*329.63*t)+0.12*sin(2*PI*392*t))*(0.8+0.2*sin(2*PI*0.5*t))+if(lt(mod(t\,0.25)\,0.02)\,0.3*(2*random(0)-1)\,0)|(0.2*sin(2*PI*196*t)+0.15*sin(2*PI*293.66*t)+0.12*sin(2*PI*440*t))*(0.8+0.2*cos(2*PI*0.5*t))+if(lt(mod(t+0.125\,0.25)\,0.02)\,0.3*(2*random(1)-1)\,0):s=44100:d=30
    quality 5. Stereo, 44.1 kHz, 1323000 samples (30 s): two chords with a
    slow swell and short noise bursts, alternating between the channels. Its
    bursts make the encoder switch between long and short blocks (the case
    that tests the decoder's exact positions), and it is the file of the
    decoding speed measurement.

mono-22050-q0-clicks-cut-from-30s.ogg (18665 bytes)
    NOT encoded: cut out of mono-22050-q0-clicks-75s.ogg by ffmpeg with stream
    copy, the original timestamps kept, as a recording cut out of a live
    stream is:
        ffmpeg -hide_banner -loglevel error -y -ss 30 \
            -i mono-22050-q0-clicks-75s.ogg -to 40 -copyts -c copy \
            -map_metadata -1 -fflags +bitexact -flags:a +bitexact \
            mono-22050-q0-clicks-cut-from-30s.ogg
    Its packets are the original's from about 29.6 s on, so its granule
    positions do not begin at 0: its first audio page says 675328, its last
    882176 (ffprobe: start_pts 652800, duration_ts 229376). Its first sample is
    the original's sample 653312 (ffprobe's start plus the 512 samples of the
    first packet, which only primes the decoder) and ffmpeg's own decoder
    gives 228864 samples for it: the tests check that the crate plays it as a
    track of its own of that length, from position 0, sample for sample the
    original's from 653312 on. (ffmpeg 7.1.5 made the same bytes twice; the
    tests check what the file decodes to, not its bytes.)

================================================================================
END
================================================================================
