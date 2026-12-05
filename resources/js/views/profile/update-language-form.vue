<script setup lang="ts">
import { useScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'
import ActionMessage from '../../components/ui/ActionMessage.vue'
import Button from '../../components/ui/Button.vue'
import ProfileSelect from '../../components/profile/ProfileSelect.vue'

const screen = useScreen()
</script>

<template>
    <section>
        <header>
            <div class="text-lg font-medium text-gray-900">
                {{ __('Language') }}
            </div>

            <p class="mt-1 text-sm text-gray-600">
                {{ __('Select your preferred language for the user interface.') }}
            </p>
        </header>

        <form class="mt-6 space-y-6" @submit.prevent="screen.call('updateLanguage')">
            <ProfileSelect name="locale" :label="__('Language')" :options="screen.state.languages" />

            <div class="flex items-center gap-4">
                <Button>{{ __('Save') }}</Button>

                <ActionMessage class="me-3" on="language-updated">
                    {{ __('Saved.') }}
                </ActionMessage>
            </div>
        </form>
    </section>
</template>
