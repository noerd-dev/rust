<script setup lang="ts">
import { useScreen } from '../composables/useScreen'
import { useModel } from '../composables/useModel'
import { bus } from '../runtime/bus'
import { __ } from '../runtime/i18n'
import DetailPage from '../components/detail/DetailPage.vue'
import ModalTitle from '../components/detail/ModalTitle.vue'
import TabPanels from '../components/detail/TabPanels.vue'
import TabPanel from '../components/detail/TabPanel.vue'
import Button from '../components/ui/Button.vue'
import InputError from '../components/ui/InputError.vue'
import InputLabel from '../components/ui/InputLabel.vue'
import TextInput from '../components/ui/TextInput.vue'

/** Confirms the deletion of the person's own account with the password. */
const screen = useScreen()
const password = useModel<string>('password')
</script>

<template>
    <DetailPage>
        <template #header>
            <ModalTitle>{{ __('Are you sure you want to delete your account?') }}</ModalTitle>
        </template>

        <TabPanels>
            <TabPanel :number="1">
                <form @submit.prevent="screen.call('deleteUser')">
                    <p class="text-sm text-gray-600">
                        {{
                            __(
                                'Once your account is deleted, all of its resources and data will be permanently deleted. Please enter your password to confirm you would like to permanently delete your account.',
                            )
                        }}
                    </p>

                    <div class="mt-6">
                        <InputLabel for="password" :value="__('Password')" />
                        <TextInput id="password" v-model="password" type="password" autocomplete="current-password" class="mt-1 block w-full" />
                        <InputError :messages="screen.errors.value.password ?? null" class="mt-2" />
                    </div>
                </form>
            </TabPanel>
        </TabPanels>

        <template #footer>
            <div class="ml-auto flex items-center gap-2">
                <Button variant="secondary" @click="bus.dispatch('closeTopModal')">
                    {{ __('Cancel') }}
                </Button>
                <Button variant="danger" icon="" @click="screen.call('deleteUser')">
                    {{ __('Delete Account') }}
                </Button>
            </div>
        </template>
    </DetailPage>
</template>
