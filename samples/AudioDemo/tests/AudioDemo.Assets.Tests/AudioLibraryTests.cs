using System;
using System.Collections.Generic;
using System.IO;
using AudioDemo.Assets;
using SilverAssertions;
using Xunit;

namespace AudioDemo.Assets.Tests;

/// <summary>The sound files beside the assembly, found by their file names, and what the backend serves them with.</summary>
public class AudioLibraryTests
{
    private static readonly AudioLibrary Library = new AudioLibrary();

    [Fact]
    public void EffectNames_lists_every_short_sound_by_its_lower_case_file_name()
        => Library.EffectNames.Should().Equal("beep.flac", "beep.mp3", "beep.wav", "buzz-seamless.flac", "buzz.flac", "chime.flac", "kick.flac", "snare.flac", "step.flac", "tick.flac", "tock.flac");

    [Fact]
    public void TrackNames_lists_every_track_by_its_lower_case_file_name()
        => Library.TrackNames.Should().Equal("ambient.ogg", "clicks-2s-48k.ogg", "clicks-48k.ogg", "clicks-cut-48k.ogg", "loop500-48k.ogg", "music.ogg", "tone441-44k.ogg", "tone500-48k.ogg");

    [Fact]
    public void GetTrack_hands_out_an_ogg_file_as_audio_ogg_with_a_strong_entity_tag()
    {
        //Arrange
        AudioFile music = Library.GetTrack("Music.OGG");

        //Act
        byte[] start = new byte[4];
        using (FileStream stream = File.OpenRead(music.Path))
        {
            stream.ReadExactly(start);
        }

        //Assert
        music.Name.Should().Be("music.ogg");
        music.ContentType.Should().Be("audio/ogg");
        music.Length.Should().Be(new FileInfo(music.Path).Length);
        music.ETag.Should().StartWith("\"");
        music.ETag.Should().EndWith("\"");
        music.ETag.Length.Should().Be(66);
        // An Ogg file starts with the capture pattern "OggS".
        System.Text.Encoding.ASCII.GetString(start).Should().Be("OggS");
    }

    [Fact]
    public void GetEffect_hands_out_each_format_with_its_content_type()
    {
        //Arrange
        string[] names = { "kick.flac", "beep.wav", "beep.mp3" };

        //Act
        List<string> types = new List<string>();
        foreach (string name in names) types.Add(Library.GetEffect(name).ContentType);

        //Assert
        types.Should().Equal("audio/flac", "audio/wav", "audio/mpeg");
    }

    [Fact]
    public void The_looping_buzz_and_the_two_second_click_track_are_served_with_their_content_types()
    {
        //Arrange
        AudioFile buzz = Library.GetEffect("buzz-seamless.flac");
        AudioFile clicks = Library.GetTrack("clicks-2s-48k.ogg");

        //Act
        byte[] buzzStart = new byte[4];
        byte[] clicksStart = new byte[4];
        using (FileStream stream = File.OpenRead(buzz.Path))
        {
            stream.ReadExactly(buzzStart);
        }
        using (FileStream stream = File.OpenRead(clicks.Path))
        {
            stream.ReadExactly(clicksStart);
        }

        //Assert
        buzz.ContentType.Should().Be("audio/flac");
        clicks.ContentType.Should().Be("audio/ogg");
        // A FLAC file starts with "fLaC", an Ogg file with "OggS".
        System.Text.Encoding.ASCII.GetString(buzzStart).Should().Be("fLaC");
        System.Text.Encoding.ASCII.GetString(clicksStart).Should().Be("OggS");
        buzz.ETag.Should().NotBe(Library.GetEffect("buzz.flac").ETag);
    }

    [Fact]
    public void GetEffect_and_GetTrack_answer_null_for_a_name_that_is_not_a_sound_of_their_set()
    {
        //Arrange
        string[] names = { "no-such-sound.flac", "AUDIO-FILES.txt", "music.ogg", "../tracks/music.ogg", null };

        //Act
        bool any = false;
        foreach (string name in names) any |= Library.GetEffect(name) != null;
        any |= Library.GetTrack("kick.flac") != null;

        //Assert
        any.Should().BeFalse();
    }

    [Fact]
    public void Entity_tags_differ_between_files_and_stay_the_same_for_one_file()
    {
        //Arrange
        AudioLibrary another = new AudioLibrary();

        //Act
        string first = Library.GetTrack("music.ogg").ETag;
        string again = another.GetTrack("music.ogg").ETag;
        string other = Library.GetTrack("ambient.ogg").ETag;

        //Assert
        again.Should().Be(first);
        other.Should().NotBe(first);
    }

    [Fact]
    public void ContentTypeOf_knows_the_four_sound_formats_and_nothing_else()
    {
        //Arrange
        string[] paths = { "a.ogg", "b.FLAC", "c.wav", "d.mp3", "e.txt", "f" };

        //Act
        List<string> types = new List<string>();
        foreach (string path in paths) types.Add(AudioLibrary.ContentTypeOf(path));

        //Assert
        types.Should().Equal("audio/ogg", "audio/flac", "audio/wav", "audio/mpeg", null, null);
    }

    [Fact]
    public void A_missing_folder_is_reported_with_what_to_do()
    {
        //Arrange
        string folder = Path.Combine(Path.GetTempPath(), "audiodemo-no-such-folder-" + Guid.NewGuid().ToString("N"));

        //Act
        Action act = () => _ = new AudioLibrary(folder);

        //Assert
        act.Should().Throw<DirectoryNotFoundException>().WithMessage("*AudioDemo.Assets project copies Audio/*");
    }
}
