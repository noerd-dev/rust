<script setup lang="ts">
import { useScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'
import ActionMessage from '../../components/ui/ActionMessage.vue'
import Button from '../../components/ui/Button.vue'
import ProfileField from '../../components/profile/ProfileField.vue'

const screen = useScreen()
</script>

<template>
    <section>
        <header>
            <div class="text-lg font-medium text-gray-900">
                {{ __('Update Password') }}
            </div>

            <p class="mt-1 text-sm text-gray-600">
                {{ __('Ensure your account is using a long, random password to stay secure.') }}
            </p>
        </header>

        <form class="mt-6 space-y-6" @submit.prevent="screen.call('updatePassword')">
            <ProfileField
                id="update_password_current_password"
                name="current_password"
                type="password"
                :label="__('Current Password')"
                autocomplete="current-password"
            />
            <ProfileField id="update_password_password" name="password" type="password" :label="__('New Password')" autocomplete="new-password" />
            <ProfileField
                id="update_password_password_confirmation"
                name="password_confirmation"
                type="password"
                :label="__('Confirm password')"
                autocomplete="new-password"
            />

            <div class="flex items-center gap-4">
                <Button>{{ __('Save') }}</Button>

                <ActionMessage class="me-3" on="password-updated">
                    {{ __('Saved.') }}
                </ActionMessage>
            </div>
        </form>
    </section>
</template>
