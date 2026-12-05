<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'
import ActionMessage from '../../components/ui/ActionMessage.vue'
import Button from '../../components/ui/Button.vue'
import InputLabel from '../../components/ui/InputLabel.vue'
import TextInput from '../../components/ui/TextInput.vue'
import ProfileField from '../../components/profile/ProfileField.vue'

const screen = useScreen()
const props = computed(() => screen.props.value)
</script>

<template>
    <section>
        <header>
            <div class="text-lg font-medium text-gray-900">
                {{ __('Profile Information') }}
            </div>

            <p class="mt-1 text-sm text-gray-600">
                {{ __("Update your account's profile information and email address.") }}
            </p>
        </header>

        <form class="mt-6 space-y-6" @submit.prevent="screen.call('updateProfileInformation')">
            <ProfileField name="name" :label="__('Name')" type="text" required autofocus autocomplete="name" />

            <div v-if="props.username !== null && props.username !== undefined">
                <InputLabel for="username" :value="__('Username')" />
                <TextInput id="username" name="username" type="text" class="mt-1 block w-full" readonly disabled :value="props.username" />
            </div>

            <div>
                <ProfileField name="email" :label="__('Email')" type="email" :required="props.emailRequired" autocomplete="email" />

                <div v-if="props.mustVerifyEmail">
                    <p class="text-sm mt-2 text-gray-800">
                        {{ __('Your email address is unverified.') }}

                        <button
                            type="button"
                            class="underline text-sm text-gray-600 hover:text-gray-900 rounded-md focus:outline-hidden focus:ring-2 focus:ring-offset-2 focus:ring-brand-border"
                            @click.prevent="screen.call('sendVerification')"
                        >
                            {{ __('Click here to re-send the verification email.') }}
                        </button>
                    </p>

                    <p v-if="props.verificationLinkSent" class="mt-2 font-medium text-sm text-green-600">
                        {{ __('A new verification link has been sent to your email address.') }}
                    </p>
                </div>
            </div>

            <div class="flex items-center gap-4">
                <Button>{{ __('Save') }}</Button>

                <ActionMessage class="me-3" on="profile-updated">
                    {{ __('Saved.') }}
                </ActionMessage>
            </div>
        </form>
    </section>
</template>
